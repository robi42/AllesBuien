//! The bounded on-disk PNG store behind the condition-icon cache.
//!
//! Nothing here is ever written into the source tree: Buienradar's artwork is
//! licensed for use, not for redistribution, so it lives only under the user's
//! XDG cache root.

use std::path::{Path, PathBuf};

use allesbuien_core::bounded_png::{bounded_png, stored_png};

/// Ceiling for one icon body, applied as it downloads and again to every
/// stored file. The 43 icons the CDN served on 24 November 2026 measured 886
/// to 2 818 B, so this is about ninety times the largest.
pub(crate) const MAX_ICON_BYTES: usize = 256 * 1024;

/// The longest side an icon may have, in pixels. The set the app asks for is
/// 96×96, so this is more than five times that, and decodes to at most 2 MiB.
const MAX_ICON_SIDE: u32 = 512;

/// Ceiling for the whole store, comfortably above the 22 documented codes and
/// their night variants, so pruning only ever fires on a vendor expansion.
pub(crate) const MAX_CACHED_ICONS: usize = 64;

/// Resolves the XDG store location, taking both roots as arguments so the
/// precedence is testable without mutating this process's environment.
#[must_use]
pub fn cache_directory(xdg_cache_home: Option<&Path>, home: &Path) -> PathBuf {
    xdg_cache_home
        .map_or_else(|| home.join(".cache"), Path::to_path_buf)
        .join("allesbuien")
        .join("icons")
}

#[must_use]
pub(crate) fn entry_path(directory: &Path, key: &str) -> PathBuf {
    directory.join(format!("{key}.png"))
}

/// Reads a stored entry, treating one that is not [`usable`] as a miss, so the
/// caller re-downloads it: a truncated or damaged file, or a picture an older
/// version stored before it was checked.
#[must_use]
pub(crate) fn read(path: &Path) -> Option<Vec<u8>> {
    stored_png(path, MAX_ICON_BYTES, MAX_ICON_SIDE)
}

/// The picture in an icon body, or [`None`] for a body past
/// [`MAX_ICON_BYTES`], one that is no whole PNG, or a picture past
/// [`MAX_ICON_SIDE`].
#[must_use]
pub(crate) fn usable(body: &[u8]) -> Option<Vec<u8>> {
    if body.len() > MAX_ICON_BYTES {
        return None;
    }
    bounded_png(body, MAX_ICON_SIDE)
}

/// Writes through a temporary file so an interrupted run cannot leave a
/// half-written entry that a later read would mistake for a complete icon.
pub(crate) fn write(directory: &Path, path: &Path, bytes: &[u8]) {
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    let pending = path.with_extension("part");
    if std::fs::write(&pending, bytes).is_ok() && std::fs::rename(&pending, path).is_err() {
        let _ = std::fs::remove_file(&pending);
    }
    prune(directory);
}

fn prune(directory: &Path) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .collect();
    files.sort();
    let excess = files.len().saturating_sub(MAX_CACHED_ICONS);
    for stale in files.into_iter().take(excess) {
        let _ = std::fs::remove_file(stale);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::tempdir;

    use allesbuien_testkit::fixtures::ONE_PIXEL_PNG as PNG;

    use super::{
        MAX_CACHED_ICONS, MAX_ICON_BYTES, MAX_ICON_SIDE, cache_directory, entry_path, read, usable,
    };

    #[test]
    fn the_xdg_root_wins_over_the_home_fallback() {
        // Given
        let xdg = PathBuf::from("/xdg-cache");
        let home = PathBuf::from("/home/someone");

        // When / Then
        assert_eq!(
            cache_directory(Some(&xdg), &home),
            PathBuf::from("/xdg-cache/allesbuien/icons")
        );
        assert_eq!(
            cache_directory(None, &home),
            PathBuf::from("/home/someone/.cache/allesbuien/icons")
        );
    }

    #[test]
    fn a_complete_entry_round_trips_while_a_damaged_one_reads_as_a_miss() {
        // Given
        let directory = tempdir().expect("temp store");
        let intact = entry_path(directory.path(), "QQ");
        let truncated = entry_path(directory.path(), "Q");
        super::write(directory.path(), &intact, PNG);
        std::fs::write(&truncated, b"\x89PN").expect("partial entry");

        // When / Then
        assert_eq!(read(&intact).as_deref(), Some(PNG));
        assert!(read(&truncated).is_none());
        assert!(read(&entry_path(directory.path(), "ZZ")).is_none());
    }

    #[test]
    fn an_oversized_body_is_never_accepted() {
        // Given: one icon followed by as much nothing as fits, and a byte more.
        let padded = |length| {
            let mut body = PNG.to_vec();
            body.resize(length, 0);
            body
        };

        // When / Then
        assert_eq!(usable(&padded(MAX_ICON_BYTES)).as_deref(), Some(PNG));
        assert_eq!(usable(&padded(MAX_ICON_BYTES + 1)), None);
    }

    #[test]
    fn an_oversized_picture_is_never_accepted_from_the_network_or_the_disk() {
        // Given: an icon whose header names `width` pixels, at bytes 16 to 19.
        let directory = tempdir().expect("temp store");
        let path = entry_path(directory.path(), "Q");
        let wide = |width: u32| {
            let mut body = PNG.to_vec();
            body[16..20].copy_from_slice(&width.to_be_bytes());
            body
        };

        // When
        std::fs::write(&path, wide(MAX_ICON_SIDE + 1)).expect("an entry from an older version");

        // Then
        assert!(usable(&wide(MAX_ICON_SIDE)).is_some());
        assert_eq!(usable(&wide(MAX_ICON_SIDE + 1)), None);
        assert_eq!(read(&path), None);
    }

    #[test]
    fn writing_leaves_no_partial_file_and_keeps_the_directory_bounded() {
        // Given
        let directory = tempdir().expect("temp store");
        for index in 0..MAX_CACHED_ICONS + 5 {
            std::fs::write(directory.path().join(format!("Z{index:03}.png")), PNG)
                .expect("filler entry");
        }

        // When
        super::write(directory.path(), &entry_path(directory.path(), "AA"), PNG);

        // Then
        let remaining: Vec<String> = std::fs::read_dir(directory.path())
            .expect("temp store")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining.len(), MAX_CACHED_ICONS);
        assert!(
            remaining.iter().all(|name| {
                std::path::Path::new(name)
                    .extension()
                    .is_none_or(|extension| extension != "part")
            }),
            "a temporary write file survived: {remaining:?}"
        );
    }
}
