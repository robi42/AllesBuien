//! Regression coverage for persistent, fail-fast frame materialisation, and for
//! the check a kept frame passes before it is served again. What the cache then
//! keeps on disk is [`super::retention_tests`]'.

use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll},
};

use tempfile::{TempDir, tempdir};

use crate::{
    radar::{GenerationId, RadarApi, RadarClient, RadarError, RadarFuture},
    radar_transport::{MAX_FRAME_BYTES, MAX_FRAME_SIDE},
    test_support::{StaticRadarApi, block_on, png, served_frame},
};

const ONE_FRAME_METADATA: &[u8] = br#"{
    "timestamp":"2026-08-29T21:15:00",
    "times":[
        {"timestamp":"2026-08-29T21:15:00","url":"fake://frame-0"}
    ]
}"#;
const OUT_OF_ORDER_METADATA: &[u8] = br#"{
    "timestamp":"2026-08-29T21:15:00",
    "times":[
        {"timestamp":"2026-08-29T21:15:00","url":"fake://frame-0"},
        {"timestamp":"2026-08-29T21:20:00","url":"fake://frame-1"},
        {"timestamp":"2026-08-29T21:25:00","url":"fake://frame-2"},
        {"timestamp":"2026-08-29T21:30:00","url":"fake://frame-3"},
        {"timestamp":"2026-08-29T21:35:00","url":"fake://frame-4"},
        {"timestamp":"2026-08-29T21:40:00","url":"fake://frame-5"}
    ]
}"#;

struct DelayedRadarApi {
    active: AtomicUsize,
    max_active: AtomicUsize,
    completions: Mutex<Vec<usize>>,
}

impl DelayedRadarApi {
    const fn new() -> Self {
        Self {
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            completions: Mutex::new(Vec::new()),
        }
    }
}

impl RadarApi for DelayedRadarApi {
    fn metadata(&self) -> RadarFuture<'_, Vec<u8>> {
        Box::pin(async { Ok(OUT_OF_ORDER_METADATA.to_vec()) })
    }

    fn frame<'a>(&'a self, url: &'a str) -> RadarFuture<'a, Vec<u8>> {
        let index = url
            .rsplit('-')
            .next()
            .expect("fixture URL has an index")
            .parse()
            .expect("fixture index is numeric");
        Box::pin(DelayedFrame {
            api: self,
            index,
            polls_remaining: 4 - index % 4,
            active: false,
        })
    }
}

struct DelayedFrame<'a> {
    api: &'a DelayedRadarApi,
    index: usize,
    polls_remaining: usize,
    active: bool,
}

impl Future for DelayedFrame<'_> {
    type Output = Result<Vec<u8>, RadarError>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let frame = self.get_mut();
        if !frame.active {
            let active = frame.api.active.fetch_add(1, Ordering::Relaxed) + 1;
            frame.api.max_active.fetch_max(active, Ordering::Relaxed);
            frame.active = true;
        }
        if frame.polls_remaining > 0 {
            frame.polls_remaining -= 1;
            context.waker().wake_by_ref();
            return Poll::Pending;
        }
        frame
            .api
            .completions
            .lock()
            .expect("completion lock")
            .push(frame.index);
        frame.api.active.fetch_sub(1, Ordering::Relaxed);
        frame.active = false;
        Poll::Ready(Ok(frame.index.to_string().into_bytes()))
    }
}

impl Drop for DelayedFrame<'_> {
    fn drop(&mut self) {
        if self.active {
            self.api.active.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Lists one frame and refuses to serve it.
struct NoFrameRadarApi;

impl RadarApi for NoFrameRadarApi {
    fn metadata(&self) -> RadarFuture<'_, Vec<u8>> {
        Box::pin(async { Ok(ONE_FRAME_METADATA.to_vec()) })
    }

    fn frame<'a>(&'a self, _url: &'a str) -> RadarFuture<'a, Vec<u8>> {
        Box::pin(async { Err(RadarError::HttpStatus { status: 503 }) })
    }
}

fn delayed_client(state: &Path) -> (Arc<DelayedRadarApi>, RadarClient) {
    let api = Arc::new(DelayedRadarApi::new());
    let client = RadarClient::new(api.clone(), state.to_path_buf());
    (api, client)
}

#[test]
fn refresh_keeps_metadata_order_when_downloads_finish_out_of_order() {
    // Given
    let state = tempdir().expect("temp state");
    let (api, client) = delayed_client(state.path());

    // When
    let refresh = block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

    // Then
    let timestamps: Vec<&str> = refresh
        .frames
        .iter()
        .map(|frame| frame.timestamp.as_str())
        .collect();
    assert_eq!(
        timestamps,
        [
            "2026-08-29T21:15:00",
            "2026-08-29T21:20:00",
            "2026-08-29T21:25:00",
            "2026-08-29T21:30:00",
            "2026-08-29T21:35:00",
            "2026-08-29T21:40:00",
        ]
    );
    assert_ne!(
        *api.completions.lock().expect("completion lock"),
        [0, 1, 2, 3, 4, 5],
        "the fake must prove completion really differed from metadata order"
    );
}

#[test]
fn refresh_keeps_exactly_four_frame_requests_in_flight() {
    // Given
    let state = tempdir().expect("temp state");
    let (api, client) = delayed_client(state.path());

    // When
    block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

    // Then
    assert_eq!(api.max_active.load(Ordering::Relaxed), 4);
}

#[test]
fn refresh_replaces_an_interrupted_temporary_frame_atomically() {
    // Given
    let state = tempdir().expect("temp state");
    let run_dir = state.path().join("runs/202608292115");
    std::fs::create_dir_all(&run_dir).expect("run directory");
    let pending = run_dir.join("frame-0.png.tmp");
    std::fs::write(&pending, b"partial").expect("interrupted frame");
    let api = Arc::new(StaticRadarApi::serving(ONE_FRAME_METADATA));
    let client = RadarClient::new(api, state.path().to_path_buf());

    // When
    block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

    // Then
    assert_eq!(
        std::fs::read(run_dir.join("frame-0.png")).expect("committed frame"),
        served_frame()
    );
    assert!(!pending.exists(), "temporary frame should be renamed");
}

/// A state directory whose only run already holds `frame` as its first, the way
/// an older version left it, and that frame's path.
fn kept_by_an_older_version(frame: &[u8]) -> (TempDir, PathBuf) {
    let state = tempdir().expect("temp state");
    let path = state.path().join("runs/202608292115/frame-0.png");
    std::fs::create_dir_all(path.parent().expect("run directory")).expect("run directory");
    std::fs::write(&path, frame).expect("a kept frame");
    (state, path)
}

/// Frames no download would let through: one that decodes to far more than it
/// weighs, one past the byte limit, and one cut short.
fn refused_frames() -> [Vec<u8>; 3] {
    let heavy = png(2, 2, &[(b"IDAT", &vec![0; MAX_FRAME_BYTES])]);
    let mut short = served_frame();
    short.pop();
    [png(MAX_FRAME_SIDE + 1, 2, &[(b"IDAT", b"")]), heavy, short]
}

#[test]
fn a_kept_frame_no_download_would_let_through_is_downloaded_again() {
    for refused in refused_frames() {
        // Given
        let (state, path) = kept_by_an_older_version(&refused);
        let api = Arc::new(StaticRadarApi::serving(ONE_FRAME_METADATA));
        let client = RadarClient::new(api.clone(), state.path().to_path_buf());

        // When
        let refresh = block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

        // Then
        assert_eq!(api.downloads(), 1);
        assert_eq!(std::fs::read(&path).expect("kept frame"), served_frame());
        assert_eq!(refresh.frames[0].bytes, served_frame());
    }
}

#[test]
fn a_refused_frame_is_gone_even_when_its_download_fails() {
    // Given
    let (state, path) = kept_by_an_older_version(&refused_frames()[0]);
    let client = RadarClient::new(Arc::new(NoFrameRadarApi), state.path().to_path_buf());

    // When
    let error = block_on(client.refresh(GenerationId(1))).expect_err("no frame to be had");

    // Then
    assert!(matches!(error, RadarError::HttpStatus { status: 503 }));
    assert!(!path.exists(), "the refused frame is still on disk");
}

#[test]
fn a_kept_frame_is_served_without_the_text_an_older_version_kept_with_it() {
    // Given
    let (state, _path) = kept_by_an_older_version(&png(
        2,
        2,
        &[(b"zTXt", b"packed text"), (b"IDAT", b"the pixels")],
    ));
    let api = Arc::new(StaticRadarApi::serving(ONE_FRAME_METADATA));
    let client = RadarClient::new(api.clone(), state.path().to_path_buf());

    // When
    let refresh = block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

    // Then
    assert_eq!(api.downloads(), 0);
    assert_eq!(refresh.frames[0].bytes, served_frame());
}
