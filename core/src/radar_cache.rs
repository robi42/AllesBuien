//! Bounded materialisation and retention for one metadata-defined radar run.
//!
//! A run accepts at most [`MAX_RUN_FRAMES`] frames: a longer `times[]` is cut
//! to its first entries in metadata order before any frame is requested, so a
//! vendor that lists more costs the radar its furthest frames, not the disk.
//! Four frame requests may be in flight: the bound is a courteous policy for a
//! free public CDN, while still letting three requests advance if one stalls.
//! Completed frames are indexed and sorted back into metadata order. Each body
//! reaches its final cache path only through a same-directory atomic rename, so
//! an interrupted temporary write never masquerades as a cached frame.
//!
//! A frame already on disk is held to the limits its download would be, since an
//! older version may have kept it before it checked any: one they refuse is
//! deleted and downloaded again. What is checked is what is returned, so nothing
//! reads the file a second time and shows what the check never saw.
//!
//! Old runs are removed before a run's first frame is asked for, not once it is
//! complete: a run that fails part-way leaves its frames behind, and a vendor
//! that never served a whole one would otherwise fill the disk with parts.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::SystemTime,
};

use futures::{StreamExt, TryStreamExt, stream};

use crate::{
    bounded_png::stored_png,
    radar::{MAX_CACHED_RUNS, MAX_RUN_FRAMES, MetadataTime, RadarApi, RadarError, RadarFrame},
    radar_transport::{MAX_FRAME_BYTES, MAX_FRAME_SIDE},
};

const MAX_CONCURRENT_FRAMES: usize = 4;

pub(crate) struct RadarCache<'a> {
    state_dir: &'a Path,
}

impl<'a> RadarCache<'a> {
    pub(crate) const fn new(state_dir: &'a Path) -> Self {
        Self { state_dir }
    }

    pub(crate) async fn materialize(
        &self,
        api: &dyn RadarApi,
        run_id: &str,
        times: Vec<MetadataTime>,
    ) -> Result<Vec<RadarFrame>, RadarError> {
        let run_dir = self.state_dir.join("runs").join(run_id);
        std::fs::create_dir_all(&run_dir)?;
        prune_runs(self.state_dir, &run_dir)?;
        let downloads = times
            .into_iter()
            .take(MAX_RUN_FRAMES)
            .enumerate()
            .map(|(index, time)| {
                let run_dir = &run_dir;
                async move {
                    let path = run_dir.join(format!("frame-{index}.png"));
                    let bytes = match stored_png(&path, MAX_FRAME_BYTES, MAX_FRAME_SIDE) {
                        Some(kept) => kept,
                        None => download(api, &time.url, &path).await?,
                    };
                    Ok::<(usize, RadarFrame), RadarError>((
                        index,
                        RadarFrame {
                            timestamp: time.timestamp,
                            bytes,
                        },
                    ))
                }
            });
        let mut indexed_frames: Vec<(usize, RadarFrame)> = stream::iter(downloads)
            .buffer_unordered(MAX_CONCURRENT_FRAMES)
            .try_collect()
            .await?;
        indexed_frames.sort_unstable_by_key(|(index, _frame)| *index);
        Ok(indexed_frames
            .into_iter()
            .map(|(_index, frame)| frame)
            .collect())
    }
}

/// Fetches the frame at `url` and keeps it at `path`, in place of any file there
/// that was not fit to serve, which goes first so a failed download leaves none.
async fn download(api: &dyn RadarApi, url: &str, path: &Path) -> Result<Vec<u8>, RadarError> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let bytes = api.frame(url).await?;
    let temporary = path.with_extension("png.tmp");
    std::fs::write(&temporary, &bytes)?;
    std::fs::rename(temporary, path)?;
    Ok(bytes)
}

/// Cuts the cache to [`MAX_CACHED_RUNS`] runs, `current_run` always among them.
///
/// The runs written longest ago go first. Their names would order them too, but
/// a name is the vendor's date for the run: one dated far ahead would stay for
/// good. The name only settles a tie.
fn prune_runs(state_dir: &Path, current_run: &Path) -> Result<(), RadarError> {
    let runs = state_dir.join("runs");
    let mut run_dirs: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(runs)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            run_dirs.push((entry.metadata()?.modified()?, entry.path()));
        }
    }
    run_dirs.sort();
    let remove_count = run_dirs.len().saturating_sub(MAX_CACHED_RUNS);
    for (_written, old_run) in run_dirs
        .into_iter()
        .filter(|(_written, run)| run != current_run)
        .take(remove_count)
    {
        std::fs::remove_dir_all(old_run)?;
    }
    Ok(())
}

#[cfg(test)]
mod retention_tests;
#[cfg(test)]
mod tests;
