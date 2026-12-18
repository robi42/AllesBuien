//! The check a picture passes before Qt may decode it, as it is downloaded and
//! again whenever it is read back from the disk.
//!
//! What a picture weighs says little about what decoding it costs. A PNG is
//! compressed, so one well inside [`crate::bounded_body`]'s limit can unpack to
//! hundreds of megabytes of pixels, or carry text that does, which Qt unpacks
//! and keeps although nothing here shows it. Measured on 12 December 2026, a
//! 255 KiB icon of 8192×8190 pixels cost Qt 510 MiB, and a 1.5 MiB radar frame
//! of the ordinary size, with text added, 1.2 GiB.
//!
//! So [`bounded_png`] reads the file's own list of chunks, unpacking nothing. It
//! refuses a picture larger than its kind ever is and copies only the chunks
//! that make up the picture, which leaves Qt nothing else to unpack. The frames
//! and icons Buienradar serves hold no other chunk and pass byte for byte.
//!
//! [`stored_png`] holds a picture on the disk to the same limits, because the
//! file may be one an older version kept before it checked any.
//!
//! Each kind's longest side sits beside its transport, with what it was sized
//! from. The time decoding takes is not bounded: pixel data padded past the
//! picture's end costs Qt no memory but up to about a second, and only
//! unpacking it here would tell.

use std::{fs::File, io::Read, path::Path};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What a picture may hold besides its header, its pixels, and its end. All are
/// of a fixed or a small size, and the format allows one of each; Qt's decoder
/// logs a line for every repeat, so a repeat is left out.
const KEPT_ONCE: [&[u8; 4]; 5] = [b"PLTE", b"tRNS", b"gAMA", b"sRGB", b"pHYs"];

/// `bytes` with nothing left in it but the picture, or [`None`] unless it is a
/// PNG, whole to its end, with no side longer than `max_side` pixels.
#[must_use]
pub fn bounded_png(bytes: &[u8], max_side: u32) -> Option<Vec<u8>> {
    let (header, mut rest) = next_chunk(bytes.strip_prefix(SIGNATURE)?)?;
    if header.kind != b"IHDR" || longest_side(header.data).is_none_or(|side| side > max_side) {
        return None;
    }
    let mut picture = [SIGNATURE, header.whole].concat();
    let mut kept = Vec::new();
    loop {
        let (chunk, after) = next_chunk(rest)?;
        match chunk.kind {
            b"IEND" => {
                picture.extend_from_slice(chunk.whole);
                return Some(picture);
            }
            b"IDAT" => picture.extend_from_slice(chunk.whole),
            kind if KEPT_ONCE.contains(&kind) && !kept.contains(&kind) => {
                kept.push(kind);
                picture.extend_from_slice(chunk.whole);
            }
            _ => {}
        }
        rest = after;
    }
}

/// The picture kept at `path`, or [`None`] for one its download would be refused
/// for: a file past `max_bytes`, or one [`bounded_png`] refuses. A file that is
/// not there, or cannot be read, is no picture either.
#[must_use]
pub fn stored_png(path: &Path, max_bytes: usize, max_side: u32) -> Option<Vec<u8>> {
    let bytes = read_within(File::open(path).ok()?, max_bytes)?;
    bounded_png(&bytes, max_side)
}

/// All `source` holds, or [`None`] when that is more than `limit` bytes, of
/// which it reads one past the limit and no more.
fn read_within(source: impl Read, limit: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let one_past = u64::try_from(limit).ok()?.saturating_add(1);
    source.take(one_past).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

/// One chunk of a PNG: its data, and the `whole` of it with the length and the
/// type before the data and the checksum after, which is Qt's to check.
struct Chunk<'a> {
    kind: &'a [u8; 4],
    data: &'a [u8],
    whole: &'a [u8],
}

/// The chunk `bytes` starts with and what follows it, or [`None`] when `bytes`
/// ends first.
fn next_chunk(bytes: &[u8]) -> Option<(Chunk<'_>, &[u8])> {
    let (length, rest) = bytes.split_first_chunk()?;
    let (kind, rest) = rest.split_first_chunk()?;
    let (data, rest) = rest.split_at_checked(usize::try_from(u32::from_be_bytes(*length)).ok()?)?;
    let (_checksum, rest) = rest.split_first_chunk::<4>()?;
    let whole = &bytes[..bytes.len() - rest.len()];
    Some((Chunk { kind, data, whole }, rest))
}

/// The longer of the two sides a header names.
fn longest_side(header: &[u8]) -> Option<u32> {
    let (width, rest) = header.split_first_chunk()?;
    let (height, _) = rest.split_first_chunk()?;
    Some(u32::from_be_bytes(*width).max(u32::from_be_bytes(*height)))
}

#[cfg(test)]
mod tests {
    use super::{bounded_png, read_within, stored_png};
    use crate::test_support::png;

    const MAX_SIDE: u32 = 100;

    /// The chunks Buienradar's frames and icons were made of on 12 December 2026.
    const AS_SERVED: &[(&[u8; 4], &[u8])] = &[
        (b"sRGB", b"\0"),
        (b"gAMA", b"\0\0\xb1\x8f"),
        (b"pHYs", b"\0\0\x0e\xc3\0\0\x0e\xc3\x01"),
        (b"IDAT", b"the first pixels"),
        (b"IDAT", b"the rest"),
    ];

    #[test]
    fn a_picture_as_buienradar_serves_it_passes_byte_for_byte() {
        // Given / When / Then
        for (width, height) in [(MAX_SIDE, MAX_SIDE), (1, MAX_SIDE), (96, 96)] {
            let served = png(width, height, AS_SERVED);
            assert_eq!(bounded_png(&served, MAX_SIDE), Some(served));
        }
    }

    #[test]
    fn a_picture_with_a_longer_side_than_its_kind_has_is_refused() {
        // Given / When / Then
        for (width, height) in [(MAX_SIDE + 1, 1), (1, MAX_SIDE + 1), (u32::MAX, u32::MAX)] {
            let served = png(width, height, AS_SERVED);
            assert_eq!(bounded_png(&served, MAX_SIDE), None, "{width}×{height}");
        }
    }

    #[test]
    fn everything_but_the_picture_is_left_out() {
        // Given: text, a colour profile, an animation, a chunk nobody knows, a
        // second palette and a second header, and bytes after the end.
        let mut served = png(
            96,
            96,
            &[
                (b"zTXt", b"packed text"),
                (b"PLTE", b"the palette"),
                (b"iCCP", b"packed profile"),
                (b"PLTE", b"another one"),
                (b"tRNS", b"its transparency"),
                (b"acTL", b"an animation"),
                (b"IDAT", b"the pixels"),
                (b"IHDR", b"\xff\xff\xff\xff\xff\xff\xff\xff"),
                (b"what", b""),
                (b"iTXt", b"more packed text"),
            ],
        );
        served.extend_from_slice(b"after the end");

        // When
        let picture = bounded_png(&served, MAX_SIDE);

        // Then
        let expected = png(
            96,
            96,
            &[
                (b"PLTE", b"the palette"),
                (b"tRNS", b"its transparency"),
                (b"IDAT", b"the pixels"),
            ],
        );
        assert_eq!(picture, Some(expected));
    }

    #[test]
    fn a_picture_on_the_disk_is_held_to_the_limits_of_its_download() {
        // Given
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("kept.png");
        let served = png(96, 96, AS_SERVED);
        std::fs::write(&path, &served).expect("a kept picture");
        let stored = |max_bytes, max_side| stored_png(&path, max_bytes, max_side);

        // When / Then
        assert_eq!(stored(served.len(), 96).as_ref(), Some(&served));
        assert_eq!(stored(served.len() - 1, 96), None);
        assert_eq!(stored(served.len(), 95), None);
        assert_eq!(stored_png(&directory.path().join("none"), 1, 1), None);
    }

    #[test]
    fn a_file_past_the_limit_is_read_one_byte_past_it() {
        // Given
        let mut file: &[u8] = &[7; 100];

        // When
        let read = read_within(&mut file, 10);

        // Then
        assert_eq!(read, None);
        assert_eq!(file.len(), 89);
    }

    #[test]
    fn a_picture_cut_short_anywhere_is_refused() {
        // Given
        let served = png(96, 96, AS_SERVED);

        // When / Then
        for length in 0..served.len() {
            assert_eq!(
                bounded_png(&served[..length], MAX_SIDE),
                None,
                "cut to {length} bytes"
            );
        }
    }

    #[test]
    fn an_answer_that_is_no_png_is_refused() {
        // Given: a web page, a PNG whose header is not its first chunk, and one
        // whose header claims to be longer than any file.
        let no_header = png(96, 96, AS_SERVED).split_off(33);
        let mut endless = png(96, 96, AS_SERVED);
        endless[8..12].copy_from_slice(&u32::MAX.to_be_bytes());

        // When / Then
        for answer in [
            b"<html>503 Service Unavailable</html>".to_vec(),
            [super::SIGNATURE, &no_header].concat(),
            endless,
        ] {
            assert_eq!(bounded_png(&answer, MAX_SIDE), None);
        }
    }
}
