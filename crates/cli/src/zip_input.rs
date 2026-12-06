//! `$MFT` and `$J` read from a zip (`mozu collect`, Velociraptor; ADR 0024), without extracting.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};

use anyhow::Context;
use flate2::read::DeflateDecoder;
use rawzip::{
    CompressionMethod, FileReader, RECOMMENDED_BUFFER_SIZE, ZipArchive, ZipArchiveEntryWayfinder,
};

/// The `-i` input: a raw `$MFT`, or a zip holding one.
pub(crate) enum Source {
    Raw(File),
    Zip(Zip),
}

impl Source {
    /// A zip when `file` starts with `PK`, else a raw `$MFT`.
    pub(crate) fn open(mut file: File) -> anyhow::Result<Self> {
        let mut magic = [0u8; 2];
        let is_zip = match file.read_exact(&mut magic) {
            Ok(()) => magic == *b"PK",
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => false,
            Err(e) => return Err(e.into()),
        };
        file.seek(SeekFrom::Start(0))?;
        Ok(if is_zip {
            Self::Zip(Zip::open(file)?)
        } else {
            Self::Raw(file)
        })
    }
}

/// A zip entry chosen for reading.
struct Chosen {
    wayfinder: ZipArchiveEntryWayfinder,
    method: CompressionMethod,
}

/// A zip with its `$MFT` entry and, if present, its journal entry.
pub(crate) struct Zip {
    archive: ZipArchive<FileReader>,
    mft: Chosen,
    journal: Option<Chosen>,
}

impl Zip {
    fn open(file: File) -> anyhow::Result<Self> {
        let mut buffer = vec![0u8; RECOMMENDED_BUFFER_SIZE];
        let archive = ZipArchive::from_file(file, &mut buffer)?;
        let (mut mfts, mut journals) = (Vec::new(), Vec::new());
        let mut entries = archive.entries(&mut buffer);
        let mut seen = 0u64;
        while let Some(entry) = entries.next_entry()? {
            seen = seen.saturating_add(1);
            check_entry_count(seen)?;
            let raw_name = entry.file_path().as_bytes();
            let Some(kind) = kind(raw_name) else {
                continue;
            };
            let name = String::from_utf8_lossy(raw_name).escape_debug().to_string();
            check_entry_size(&name, entry.uncompressed_size_hint())?;
            anyhow::ensure!(
                !entry.flags().is_encrypted(),
                "zip entry \"{name}\" is encrypted"
            );
            let method = entry.compression_method();
            anyhow::ensure!(
                method == CompressionMethod::STORE || method == CompressionMethod::DEFLATE,
                "zip entry \"{name}\" uses compression method {method}; only stored and DEFLATE are read"
            );
            let chosen = Chosen {
                wayfinder: entry.wayfinder(),
                method,
            };
            match kind {
                Kind::Mft => mfts.push((name, chosen)),
                Kind::Journal => journals.push((name, chosen)),
            }
        }
        let mft = only(mfts, "$MFT")?.context("the zip has no $MFT entry")?;
        let journal = only(journals, "$J")?;
        Ok(Self {
            archive,
            mft,
            journal,
        })
    }

    /// The `$MFT` entry's bytes; size and CRC32 are checked as they are read.
    pub(crate) fn mft(&self) -> anyhow::Result<Box<dyn Read + '_>> {
        self.reader(&self.mft)
    }

    /// The journal entry's bytes, if the zip has one.
    pub(crate) fn journal(&self) -> anyhow::Result<Option<Box<dyn Read + '_>>> {
        self.journal.as_ref().map(|j| self.reader(j)).transpose()
    }

    fn reader(&self, chosen: &Chosen) -> anyhow::Result<Box<dyn Read + '_>> {
        let entry = self.archive.get_entry(chosen.wayfinder)?;
        let compressed = entry.reader();
        Ok(if chosen.method == CompressionMethod::DEFLATE {
            Box::new(entry.verifying_reader(DeflateDecoder::new(compressed)))
        } else {
            Box::new(entry.verifying_reader(compressed))
        })
    }
}

/// The one entry in `found`, or none; more than one is an error naming them all.
fn only(found: Vec<(String, Chosen)>, what: &str) -> anyhow::Result<Option<Chosen>> {
    if found.len() > 1 {
        let names: Vec<String> = found
            .iter()
            .map(|(name, _)| format!("\"{name}\""))
            .collect();
        anyhow::bail!(
            "the zip has more than one {what} entry: {}",
            names.join(", ")
        );
    }
    Ok(found.into_iter().next().map(|(_, chosen)| chosen))
}

/// What a zip entry holds, judged by its file name alone.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Mft,
    Journal,
}

/// Zips with more entries are refused (ADR 0024).
const MAX_ENTRIES: u64 = 100_000;
/// Entries we read whose declared size is larger are refused (ADR 0024).
const MAX_ENTRY_SIZE: u64 = 64 << 30;

/// Fails once `seen` entries exceed [`MAX_ENTRIES`].
fn check_entry_count(seen: u64) -> anyhow::Result<()> {
    anyhow::ensure!(
        seen <= MAX_ENTRIES,
        "the zip has more than {MAX_ENTRIES} entries"
    );
    Ok(())
}

/// Fails when the declared `size` of entry `name` (already escaped) exceeds [`MAX_ENTRY_SIZE`].
fn check_entry_size(name: &str, size: u64) -> anyhow::Result<()> {
    anyhow::ensure!(
        size <= MAX_ENTRY_SIZE,
        "zip entry \"{name}\" declares {size} bytes, more than the {MAX_ENTRY_SIZE} allowed"
    );
    Ok(())
}

/// The kind of the entry named `name` (raw bytes from the zip), if it is one we read: its last
/// `/`- or `\`-separated part after `%XX` decoding, ASCII case-insensitive.
fn kind(name: &[u8]) -> Option<Kind> {
    let decoded = percent_decoded(name);
    let file = decoded
        .rsplit(|&b| b == b'/' || b == b'\\')
        .next()
        .unwrap_or_default();
    let is = |expected: &[u8]| file.eq_ignore_ascii_case(expected);
    if is(b"$MFT") {
        Some(Kind::Mft)
    } else if is(b"$J") || is(b"$UsnJrnl:$J") {
        Some(Kind::Journal)
    } else {
        None
    }
}

/// `name` with each `%XX` (two hex digits) replaced by its byte; other `%` are kept.
fn percent_decoded(name: &[u8]) -> Vec<u8> {
    let hex = |b: u8| {
        char::from(b)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let mut out = Vec::with_capacity(name.len());
    let mut rest = name;
    while let Some((&first, tail)) = rest.split_first() {
        if let [b'%', high, low, ..] = rest
            && let (Some(high), Some(low)) = (hex(*high), hex(*low))
        {
            out.push(high << 4 | low);
            rest = rest.get(3..).unwrap_or_default();
        } else {
            out.push(first);
            rest = tail;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A deflated zip holding `$MFT` and `$J`.
    fn small_zip() -> anyhow::Result<Vec<u8>> {
        let mut archive = rawzip::ZipArchiveWriter::new(Vec::new());
        for (name, bytes) in [("$MFT", &b"FILE0 mft bytes"[..]), ("$J", b"usn bytes")] {
            let (mut entry, config) = archive
                .new_file(name)
                .compression_method(CompressionMethod::DEFLATE)
                .start()?;
            let encoder =
                flate2::write::DeflateEncoder::new(&mut entry, flate2::Compression::default());
            let mut writer = config.wrap(encoder);
            writer.write_all(bytes)?;
            let (encoder, descriptor) = writer.finish()?;
            encoder.finish()?;
            entry.finish(descriptor)?;
        }
        Ok(archive.finish()?)
    }

    /// Opens `bytes` as `-i` would and reads both entries to the end; any error is fine.
    fn open_and_read(bytes: &[u8]) -> anyhow::Result<()> {
        static CASE: AtomicU32 = AtomicU32::new(0);
        let case = CASE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mozu-zip-{}-{case}", std::process::id()));
        std::fs::write(&path, bytes)?;
        let result = (|| {
            if let Source::Zip(zip) = Source::open(File::open(&path)?)? {
                std::io::copy(&mut zip.mft()?, &mut std::io::sink())?;
                if let Some(mut journal) = zip.journal()? {
                    std::io::copy(&mut journal, &mut std::io::sink())?;
                }
            }
            Ok(())
        })();
        std::fs::remove_file(&path)?;
        result
    }

    proptest! {
        /// Arbitrary bytes after `PK`: an error, never a panic.
        #[test]
        fn arbitrary_bytes_after_pk_never_panic(tail in proptest::collection::vec(any::<u8>(), 0..512)) {
            let mut bytes = b"PK".to_vec();
            bytes.extend(tail);
            let _ = open_and_read(&bytes);
        }

        /// A valid zip with one byte changed: read or refused, never a panic.
        #[test]
        fn a_zip_with_one_changed_byte_never_panics(at in any::<prop::sample::Index>(), byte in any::<u8>()) {
            let mut bytes = small_zip().map_err(|e| TestCaseError::fail(e.to_string()))?;
            let at = at.index(bytes.len());
            if let Some(b) = bytes.get_mut(at) {
                *b = byte;
            }
            let _ = open_and_read(&bytes);
        }
    }

    #[test]
    fn the_small_zip_reads_cleanly() -> anyhow::Result<()> {
        open_and_read(&small_zip()?)
    }

    #[test]
    fn mft_is_found_by_its_file_name_in_any_folder_case_or_encoding() {
        for name in [
            "$MFT",
            "C/$MFT",
            "uploads/ntfs/%5C%5C.%5CC%3A/$MFT",
            "uploads/auto/C%3A/%24MFT",
            r"C\$MFT",
            "$mft",
        ] {
            assert_eq!(kind(name.as_bytes()), Some(Kind::Mft), "{name}");
        }
    }

    #[test]
    fn journal_is_found_by_its_stream_or_file_name() {
        for name in [
            "$J",
            "C/$Extend/$UsnJrnl:$J",
            "C/$Extend/$UsnJrnl%3A$J",
            "uploads/auto/C%3A/%24Extend/%24UsnJrnl%3A%24J",
        ] {
            assert_eq!(kind(name.as_bytes()), Some(Kind::Journal), "{name}");
        }
    }

    #[test]
    fn bad_escapes_are_kept_as_they_are() {
        assert_eq!(percent_decoded(b"%G1%4%"), b"%G1%4%");
        assert_eq!(percent_decoded(b"%24J%"), b"$J%");
    }

    #[test]
    fn more_than_100_000_entries_are_refused() {
        assert!(check_entry_count(MAX_ENTRIES).is_ok());
        assert!(check_entry_count(MAX_ENTRIES + 1).is_err());
    }

    #[test]
    fn an_entry_declared_larger_than_64_gib_is_refused() {
        assert!(check_entry_size("$MFT", 64 << 30).is_ok());
        assert!(check_entry_size("$MFT", (64 << 30) + 1).is_err());
    }

    #[test]
    fn other_names_are_not_read() {
        for name in [
            "$MFTMirr",
            "x$MFT",
            "$MFT.bak",
            "$MFT/",
            "$Max",
            "$Boot",
            "$SDS",
            "meta.json",
            "",
        ] {
            assert_eq!(kind(name.as_bytes()), None, "{name}");
        }
    }
}
