//! What the radar cache keeps on disk: never more than [`MAX_CACHED_RUNS`] runs,
//! whether they completed or not, and never less than the run being downloaded.

use std::{
    fs::File,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use tempfile::tempdir;

use super::{MAX_CACHED_RUNS, prune_runs};
use crate::{
    radar::{GenerationId, RadarApi, RadarClient, RadarError, RadarFuture},
    test_support::{StaticRadarApi, block_on},
};

const OLDEST_RUN_METADATA: &[u8] = br#"{
    "timestamp":"2020-01-01T00:00:00",
    "times":[
        {"timestamp":"2020-01-01T00:00:00","url":"fake://frame-0"}
    ]
}"#;

#[test]
fn refresh_never_prunes_the_run_it_just_materialised() {
    // Given
    let state = tempdir().expect("temp state");
    let runs = state.path().join("runs");
    for run_id in ["202601010000", "202601020000", "202601030000"] {
        std::fs::create_dir_all(runs.join(run_id)).expect("cached run");
    }
    let api = Arc::new(StaticRadarApi::serving(OLDEST_RUN_METADATA));
    let client = RadarClient::new(api, state.path().to_path_buf());

    // When
    block_on(client.refresh(GenerationId(1))).expect("refresh succeeds");

    // Then
    assert!(
        runs.join("202001010000/frame-0.png").exists(),
        "the current run must be excluded from pruning candidates"
    );
}

#[test]
fn prune_removes_oldest_runs_when_eight_exist() {
    // Given
    let state = tempdir().expect("temp state");
    let runs = state.path().join("runs");
    std::fs::create_dir(&runs).expect("runs directory");
    for index in 0..8 {
        std::fs::create_dir(runs.join(format!("run-{index:02}"))).expect("run directory");
    }

    // When
    prune_runs(state.path(), &runs.join("run-07")).expect("prune succeeds");

    // Then
    let remaining = std::fs::read_dir(runs).expect("read runs").count();
    assert_eq!(remaining, MAX_CACHED_RUNS);
    assert!(!state.path().join("runs/run-00").exists());
    assert!(!state.path().join("runs/run-01").exists());
}

#[test]
fn prune_removes_the_run_written_longest_ago_whatever_date_it_claims() {
    // Given: four runs, the first of them dated far ahead by the vendor.
    let state = tempdir().expect("temp state");
    let runs = state.path().join("runs");
    for (hours_ago, run_id) in [
        (3, "999912312359"),
        (2, "202608292100"),
        (1, "202608292105"),
        (0, "202608292110"),
    ] {
        std::fs::create_dir_all(runs.join(run_id)).expect("cached run");
        File::open(runs.join(run_id))
            .and_then(|run| run.set_modified(SystemTime::now() - Duration::from_hours(hours_ago)))
            .expect("a run written at a known time");
    }

    // When
    prune_runs(state.path(), &runs.join("202608292110")).expect("prune succeeds");

    // Then
    assert!(!runs.join("999912312359").exists());
    assert!(runs.join("202608292100").exists());
}

/// Publishes a new run on every refresh and never serves all of one.
#[derive(Default)]
struct HalfServedRadarApi {
    refreshes: AtomicUsize,
}

impl RadarApi for HalfServedRadarApi {
    fn metadata(&self) -> RadarFuture<'_, Vec<u8>> {
        let minute = self.refreshes.fetch_add(1, Ordering::Relaxed);
        let metadata = format!(
            r#"{{"timestamp":"2026-08-29T21:{minute:02}:00","times":[
                {{"timestamp":"2026-08-29T21:15:00","url":"fake://served"}},
                {{"timestamp":"2026-08-29T21:20:00","url":"fake://refused"}}
            ]}}"#
        );
        Box::pin(async { Ok(metadata.into_bytes()) })
    }

    fn frame<'a>(&'a self, url: &'a str) -> RadarFuture<'a, Vec<u8>> {
        Box::pin(async move {
            if url == "fake://served" {
                Ok(b"png".to_vec())
            } else {
                Err(RadarError::HttpStatus { status: 500 })
            }
        })
    }
}

#[test]
fn runs_that_fail_part_way_never_outgrow_the_cache() {
    // Given
    let state = tempdir().expect("temp state");
    let api = Arc::new(HalfServedRadarApi::default());
    let client = RadarClient::new(api, state.path().to_path_buf());

    for _ in 0..3 * MAX_CACHED_RUNS {
        // When
        block_on(client.refresh(GenerationId(1))).expect_err("half a run is a failed one");

        // Then
        let runs = std::fs::read_dir(state.path().join("runs"))
            .expect("read runs")
            .count();
        assert!(runs <= MAX_CACHED_RUNS, "{runs} runs on disk");
    }
}
