//! Windows baseline: which files a clean install has. Keys are `NormPath` segments with the
//! ADR 0012 rules applied; the same function builds and looks up keys (ADR 0002 #2).

mod facts;
mod normalize;
mod vwr;

use std::collections::BTreeSet;
use std::io::{Read, Write};

use fst::{IntoStreamer, Streamer};

use facts::Facts;
use normalize::NORMALIZATION_VERSION;

/// Fatal problems building or loading a baseline.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("reading VanillaWindowsReference CSV: {0}")]
    Csv(#[from] csv::Error),
    #[error("baseline index: {0}")]
    Fst(#[from] fst::Error),
    #[error("writing baseline: {0}")]
    Io(#[from] std::io::Error),
    #[error("VanillaWindowsReference CSV has no FullName column")]
    NoFullNameColumn,
    #[error("not a baseline file")]
    NotABaseline,
    #[error("baseline uses normalization version {0}; this build expects {NORMALIZATION_VERSION}")]
    NormalizationVersion(u32),
    #[error("baseline format version {0}; this build reads version {FORMAT_VERSION}")]
    FormatVersion(u32),
    #[error("baseline header: {0}")]
    Header(#[from] serde_json::Error),
    #[error("baseline header of {0} bytes is too long")]
    HeaderTooLong(u32),
    #[error("baseline built by an older mozu; rebuild it with `mozu baseline build`")]
    OldFormat,
    #[error("the input does not show the Windows {0} (ADR 0028), so the baseline cannot record it")]
    MissingFact(&'static str),
}

/// File layout (ADR 0027): magic; format version, normalization version and header length
/// (`u32` LE each); the JSON header; then the fst set.
const MAGIC: [u8; 8] = *b"MOZUBL\0\0";
const FORMAT_VERSION: u32 = 1;
/// Magic of the files before the header (normalization version only).
const OLD_MAGIC: &[u8] = b"NTFSBL\0\0";
const PREFIX_LEN: usize = MAGIC.len() + 3 * 4;
/// Longer headers are refused, so a crafted length cannot make `load` slow (ADR 0027).
const MAX_HEADER_LEN: u32 = 4096;

/// UTF-16 units as big-endian bytes, so byte order equals unit order (fst needs sorted keys).
fn big_endian(key: &[u16]) -> Vec<u8> {
    key.iter().flat_map(|u| u.to_be_bytes()).collect()
}

/// Whether a file is part of the baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Standard,
    Outside,
}

/// Builds a baseline file from a VanillaWindowsReference CSV.
pub fn build(vwr: impl Read, out: impl Write) -> Result<(), Error> {
    let mut builder = Builder::default();
    vwr::read(vwr, &mut builder)?;
    builder.write(out)
}

/// Collects the files and directories of a clean install, then writes its baseline file.
#[derive(Debug, Default)]
pub struct Builder {
    keys: BTreeSet<Vec<u16>>,
    facts: Facts,
}

impl Builder {
    /// A directory of the install, as segments from the root down; it only tells facts.
    pub fn add_dir(&mut self, segments: &[&[u16]]) {
        self.facts.add_dir(segments);
    }

    /// A file of the install, as segments from the root down.
    pub fn add_file(&mut self, segments: &[&[u16]]) {
        self.facts.add_file(segments);
        self.keys.extend(normalize::key(segments));
    }

    /// Any path of a file of the install (a file has one per hard link); it only tells facts.
    pub fn add_link(&mut self, segments: &[&[u16]]) {
        self.facts.add_file(segments);
    }

    /// Writes the baseline file; fails when the input did not show a header fact.
    pub fn write(self, mut out: impl Write) -> Result<(), Error> {
        let header = serde_json::to_vec(&self.facts.header()?)?;
        let header_len = u32::try_from(header.len()).unwrap_or(u32::MAX);
        if header_len > MAX_HEADER_LEN {
            return Err(Error::HeaderTooLong(header_len));
        }
        out.write_all(&MAGIC)?;
        out.write_all(&FORMAT_VERSION.to_le_bytes())?;
        out.write_all(&NORMALIZATION_VERSION.to_le_bytes())?;
        out.write_all(&header_len.to_le_bytes())?;
        out.write_all(&header)?;
        let mut set = fst::SetBuilder::new(out)?;
        for key in &self.keys {
            set.insert(big_endian(key))?;
        }
        set.finish()?;
        Ok(())
    }
}

/// A loaded baseline.
#[derive(Debug)]
pub struct Baseline {
    keys: fst::Set<Vec<u8>>,
}

impl Baseline {
    pub fn load(mut file: Vec<u8>) -> Result<Self, Error> {
        if file.starts_with(OLD_MAGIC) {
            return Err(Error::OldFormat);
        }
        let field = |at: usize| {
            file.get(at..at + 4)
                .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                .map(u32::from_le_bytes)
        };
        let (Some(magic), Some(format), Some(version), Some(header_len)) = (
            file.first_chunk::<8>().copied(),
            field(8),
            field(12),
            field(16),
        ) else {
            return Err(Error::NotABaseline);
        };
        if magic != MAGIC {
            return Err(Error::NotABaseline);
        }
        if format != FORMAT_VERSION {
            return Err(Error::FormatVersion(format));
        }
        if version != NORMALIZATION_VERSION {
            return Err(Error::NormalizationVersion(version));
        }
        if header_len > MAX_HEADER_LEN {
            return Err(Error::HeaderTooLong(header_len));
        }
        let start = usize::try_from(header_len)
            .ok()
            .and_then(|len| PREFIX_LEN.checked_add(len))
            .filter(|&start| start <= file.len())
            .ok_or(Error::NotABaseline)?;
        // Only checked: the analysis does not use the header.
        serde_json::from_slice::<facts::Header>(file.get(PREFIX_LEN..start).unwrap_or_default())?;
        file.drain(..start);
        let keys = fst::Set::new(file)?;
        // fst trusts its input; the checksum catches corrupted files (not crafted ones).
        keys.as_fst().verify()?;
        Ok(Self { keys })
    }

    /// Status of a file given its path segments from the root down.
    pub fn status(&self, segments: &[&[u16]]) -> Status {
        match normalize::key(segments) {
            Some(key) if self.keys.contains(big_endian(&key)) => Status::Standard,
            _ => Status::Outside,
        }
    }

    /// Whether the baseline has a file anywhere under the folder given as segments from the root.
    /// The folder is normalized like a file path, so a profile folder itself (`Users\<name>`)
    /// is not generalized (ADR 0015).
    pub fn has_folder(&self, segments: &[&[u16]]) -> bool {
        let Some(mut key) = normalize::key(segments) else {
            return false;
        };
        key.push(u16::from(b'\\'));
        let prefix = big_endian(&key);
        // Keys sort after their prefix, so the first key from it on tells.
        let mut from = self.keys.range().ge(&prefix).into_stream();
        from.next().is_some_and(|first| first.starts_with(&prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fact lines every fixture needs (ADR 0028): an edition, a kernel version and a language.
    const FACTS: &str = r#""C:\Windows\System32\spp\tokens\skus\FixtureEdition\x.xrm-ms"
"C:\Windows\WinSxS\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.26100.1742_none_0\ntoskrnl.exe"
"C:\Windows\System32\en-US\x.dll.mui"
"#;

    const VWR: &str = r#""DirectoryName","Name","FullName","Length"
"C:\Windows","notepad.exe","C:\Windows\notepad.exe","1"
"C:\Users\alice","NTUSER.DAT","C:\Users\alice\NTUSER.DAT","1"
"","","C:\Windows\System32\spp\tokens\skus\FixtureEdition\x.xrm-ms",""
"","","C:\Windows\WinSxS\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.26100.1742_none_0\ntoskrnl.exe",""
"","","C:\Windows\System32\en-US\x.dll.mui",""
"#;

    #[test]
    fn a_built_file_starts_with_the_versions_and_the_json_header() -> Result<(), Error> {
        let (mut first, mut second) = (Vec::new(), Vec::new());
        build(VWR.as_bytes(), &mut first)?;
        build(VWR.as_bytes(), &mut second)?;

        let json =
            br#"{"edition":["FixtureEdition"],"build":26100,"ubr":1742,"language":["en-US"]}"#;
        let mut prefix = b"MOZUBL\0\0".to_vec();
        prefix.extend(1u32.to_le_bytes());
        prefix.extend(NORMALIZATION_VERSION.to_le_bytes());
        prefix.extend(u32::try_from(json.len()).unwrap_or(u32::MAX).to_le_bytes());
        prefix.extend(json);
        assert_eq!(first.get(..prefix.len()), Some(prefix.as_slice()));
        assert_eq!(first, second);
        Ok(())
    }

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn status(baseline: &Baseline, path: &[&str]) -> Status {
        let segments: Vec<Vec<u16>> = path.iter().map(|s| units(s)).collect();
        let refs: Vec<&[u16]> = segments.iter().map(Vec::as_slice).collect();
        baseline.status(&refs)
    }

    #[test]
    fn built_file_loads_and_looks_up_standard_and_outside() -> Result<(), Error> {
        let mut file = Vec::new();
        build(VWR.as_bytes(), &mut file)?;

        let baseline = Baseline::load(file)?;

        assert_eq!(
            status(&baseline, &["WINDOWS", "Notepad.EXE"]),
            Status::Standard
        );
        assert_eq!(
            status(&baseline, &["Users", "bob", "ntuser.dat"]),
            Status::Standard
        );
        assert_eq!(status(&baseline, &["Windows", "calc.exe"]), Status::Outside);
        assert_eq!(
            status(&baseline, &["Windows\\notepad.exe"]),
            Status::Outside
        );
        Ok(())
    }

    #[test]
    fn a_folder_is_in_the_baseline_when_a_file_is_under_it() -> Result<(), Error> {
        let vwr = r#""FullName"
"C:\Windows\System32\spp\tokens\skus\ServerStandardEval\x.xrm-ms"
"#;
        let vwr = format!("{vwr}{FACTS}");
        let mut file = Vec::new();
        build(vwr.as_bytes(), &mut file)?;
        let baseline = Baseline::load(file)?;
        let has = |path: &[&str]| {
            let segments: Vec<Vec<u16>> = path.iter().map(|s| units(s)).collect();
            let refs: Vec<&[u16]> = segments.iter().map(Vec::as_slice).collect();
            baseline.has_folder(&refs)
        };
        let skus = ["WINDOWS", "system32", "SPP", "tokens", "skus"];
        let under_skus = |name: &'static str| [&skus[..], &[name]].concat();

        assert!(has(&under_skus("serverstandardeval")));
        assert!(has(&skus));
        assert!(!has(&under_skus("ServerStandard")));
        assert!(!has(&under_skus("Professional")));
        assert!(!has(&[
            &under_skus("ServerStandardEval")[..],
            &["x.xrm-ms"]
        ]
        .concat()));
        Ok(())
    }

    #[test]
    fn wrong_magic_or_normalization_version_is_an_error() -> Result<(), Error> {
        let mut file = Vec::new();
        build(VWR.as_bytes(), &mut file)?;

        let mut wrong_magic = file.clone();
        wrong_magic[0] ^= 0xFF;
        assert!(matches!(
            Baseline::load(wrong_magic),
            Err(Error::NotABaseline)
        ));

        let mut other_version = file.clone();
        other_version[12..16].copy_from_slice(&(NORMALIZATION_VERSION + 1).to_le_bytes());
        assert!(matches!(
            Baseline::load(other_version),
            Err(Error::NormalizationVersion(v)) if v == NORMALIZATION_VERSION + 1
        ));

        assert!(matches!(
            Baseline::load(b"NTFS".to_vec()),
            Err(Error::NotABaseline)
        ));
        Ok(())
    }

    #[test]
    fn an_old_header_less_file_is_refused_with_a_rebuild_message() {
        let mut old = b"NTFSBL\0\0".to_vec();
        old.extend(2u32.to_le_bytes());
        old.extend([0u8; 32]);

        let error = Baseline::load(old).err();

        assert!(matches!(error, Some(Error::OldFormat)), "{error:?}");
        assert_eq!(
            error.map(|e| e.to_string()).unwrap_or_default(),
            "baseline built by an older mozu; rebuild it with `mozu baseline build`"
        );
    }

    /// A valid file with its header replaced by `json` and its format version by `format`.
    fn with_header(format: u32, json: &[u8]) -> Result<Vec<u8>, Error> {
        let mut file = Vec::new();
        build(VWR.as_bytes(), &mut file)?;
        let header_len = u32::from_le_bytes([file[16], file[17], file[18], file[19]]) as usize;
        let mut out = file[..8].to_vec();
        out.extend(format.to_le_bytes());
        out.extend(&file[12..16]);
        out.extend(u32::try_from(json.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend(json);
        out.extend(&file[PREFIX_LEN + header_len..]);
        Ok(out)
    }

    #[test]
    fn another_format_version_is_refused() -> Result<(), Error> {
        let file = with_header(
            2,
            br#"{"edition":["E"],"build":1,"ubr":2,"language":["en-US"]}"#,
        )?;
        assert!(matches!(Baseline::load(file), Err(Error::FormatVersion(2))));
        Ok(())
    }

    #[test]
    fn a_header_longer_than_4096_bytes_is_refused_on_load_and_on_write() -> Result<(), Error> {
        let file = with_header(1, &[b' '; 4097])?;
        assert!(matches!(
            Baseline::load(file),
            Err(Error::HeaderTooLong(4097))
        ));

        let mut builder = Builder::default();
        let edition: Vec<Vec<u16>> = ["Windows", "System32", "spp", "tokens", "skus"]
            .iter()
            .map(|s| units(s))
            .collect();
        for n in 0..500 {
            let name = units(&format!("Edition{n:04}"));
            let mut segments: Vec<&[u16]> = edition.iter().map(Vec::as_slice).collect();
            segments.push(&name);
            builder.add_dir(&segments);
        }
        build_facts_into(&mut builder);
        assert!(matches!(
            builder.write(Vec::new()),
            Err(Error::HeaderTooLong(_))
        ));
        Ok(())
    }

    /// Adds the kernel and language of `FACTS` to `builder`.
    fn build_facts_into(builder: &mut Builder) {
        let path = |p: &str| -> Vec<Vec<u16>> { p.split('\\').map(units).collect() };
        let kernel = path(
            r"Windows\WinSxS\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.26100.1742_none_0",
        );
        let mui = path(r"Windows\System32\en-US\x.dll.mui");
        builder.add_dir(&kernel.iter().map(Vec::as_slice).collect::<Vec<_>>());
        builder.add_file(&mui.iter().map(Vec::as_slice).collect::<Vec<_>>());
    }

    #[test]
    fn a_header_that_is_not_exactly_the_schema_is_refused() -> Result<(), Error> {
        for json in [
            &br#"{"edition":["E"],"build":1,"ubr":2,"language":["en-US"],"source":"x"}"#[..],
            br#"{"edition":["E"],"build":1,"language":["en-US"]}"#,
            br#"{"edition":["E"],"build":1,"ubr":2,"language":["en-US"]"#,
            b"\xff\xfe",
        ] {
            let file = with_header(1, json)?;
            assert!(
                matches!(Baseline::load(file), Err(Error::Header(_))),
                "{}",
                String::from_utf8_lossy(json)
            );
        }
        Ok(())
    }

    proptest::proptest! {
        /// A valid prefix (versions and any header length), then arbitrary bytes: an error or a
        /// baseline, never a panic.
        #[test]
        fn any_bytes_after_the_prefix_never_panic(
            header_len in 0u32..5000,
            tail in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..512),
        ) {
            let mut file = MAGIC.to_vec();
            file.extend(FORMAT_VERSION.to_le_bytes());
            file.extend(NORMALIZATION_VERSION.to_le_bytes());
            file.extend(header_len.to_le_bytes());
            file.extend(tail);
            let _ = Baseline::load(file);
        }
    }

    #[test]
    fn a_directory_tells_facts_but_is_not_a_key() -> Result<(), Error> {
        let mut builder = Builder::default();
        let temp = [units("Windows"), units("Temp")];
        builder.add_dir(&[temp[0].as_slice(), temp[1].as_slice()]);
        build_facts_into(&mut builder);
        let edition: Vec<Vec<u16>> = ["Windows", "System32", "spp", "tokens", "skus", "E"]
            .iter()
            .map(|s| units(s))
            .collect();
        builder.add_dir(&edition.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let mut file = Vec::new();
        builder.write(&mut file)?;

        let baseline = Baseline::load(file)?;

        assert_eq!(status(&baseline, &["Windows", "Temp"]), Status::Outside);
        Ok(())
    }

    #[test]
    fn corrupted_index_is_an_error() -> Result<(), Error> {
        let mut file = Vec::new();
        build(VWR.as_bytes(), &mut file)?;
        let header_len = u32::from_le_bytes([file[16], file[17], file[18], file[19]]) as usize;
        let fst_start = PREFIX_LEN + header_len;
        let middle = fst_start + (file.len() - fst_start) / 2;
        file[middle] ^= 0x55;

        assert!(Baseline::load(file).is_err());
        Ok(())
    }
}
