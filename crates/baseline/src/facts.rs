//! A baseline's edition, build and language, read from the names of its folders (ADR 0028).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::Error;

/// The baseline file header (ADR 0027): what the analysis compares with the host.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Header {
    pub(crate) edition: Vec<String>,
    pub(crate) build: u32,
    pub(crate) ubr: u32,
    pub(crate) language: Vec<String>,
}

/// What the folders and files seen so far tell.
#[derive(Debug, Default)]
pub(crate) struct Facts {
    edition: BTreeSet<String>,
    /// The highest `os-kernel` version: major, minor, build, UBR.
    version: Option<[u32; 4]>,
    language: BTreeSet<String>,
}

impl Facts {
    /// A directory that exists, as segments from the root down.
    pub(crate) fn add_dir(&mut self, segments: &[&[u16]]) {
        const SKUS: [&str; 5] = ["Windows", "System32", "spp", "tokens", "skus"];
        if let Some(name) = right_under(segments, &SKUS) {
            self.edition.insert(String::from_utf16_lossy(name));
        }
        if let Some(name) = right_under(segments, &["Windows", "WinSxS"])
            && let Some(version) = kernel_version(name)
        {
            self.version = self.version.max(Some(version));
        }
    }

    /// The header, or the first fact the folders did not show.
    pub(crate) fn header(self) -> Result<Header, Error> {
        if self.edition.is_empty() {
            return Err(Error::MissingFact("edition"));
        }
        let [_, _, build, ubr] = self.version.ok_or(Error::MissingFact("build"))?;
        if self.language.is_empty() {
            return Err(Error::MissingFact("language"));
        }
        Ok(Header {
            edition: self.edition.into_iter().collect(),
            build,
            ubr,
            language: self.language.into_iter().collect(),
        })
    }

    /// A file that exists, as segments from the root down.
    pub(crate) fn add_file(&mut self, segments: &[&[u16]]) {
        if let Some((file, folder)) = segments.split_last()
            && ends_with_ascii(file, ".mui")
            && let Some(name) = right_under(folder, &["Windows", "System32"])
            && let Some(tag) = language_tag(name)
        {
            self.language.insert(tag);
        }
    }
}

/// The version in a `WinSxS` folder name `amd64_microsoft-windows-os-kernel_<key>_<a.b.c.d>_…`.
fn kernel_version(name: &[u16]) -> Option<[u32; 4]> {
    const PREFIX: &str = "amd64_microsoft-windows-os-kernel_";
    let name = String::from_utf16(name).ok()?;
    let head = name.get(..PREFIX.len())?;
    if !head.eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let token = name.split('_').nth(3)?;
    let mut parts = token.split('.').map(|part| part.parse::<u32>().ok());
    let version = [
        parts.next()??,
        parts.next()??,
        parts.next()??,
        parts.next()??,
    ];
    parts.next().is_none().then_some(version)
}

/// `ll-CC` or `ll-Ssss-CC` (2–3 letter language, 4-letter script, 2-letter region) in canonical
/// case, or `None` for any other name.
fn language_tag(name: &[u16]) -> Option<String> {
    let name = String::from_utf16(name).ok()?;
    let parts: Vec<&str> = name.split('-').collect();
    let letters = |part: &str, sizes: &[usize]| {
        sizes.contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphabetic())
    };
    let tag = match parts.as_slice() {
        [language, region] if letters(language, &[2, 3]) && letters(region, &[2]) => {
            format!(
                "{}-{}",
                language.to_ascii_lowercase(),
                region.to_ascii_uppercase()
            )
        }
        [language, script, region]
            if letters(language, &[2, 3]) && letters(script, &[4]) && letters(region, &[2]) =>
        {
            let (first, rest) = script.split_at(1);
            format!(
                "{}-{}{}-{}",
                language.to_ascii_lowercase(),
                first.to_ascii_uppercase(),
                rest.to_ascii_lowercase(),
                region.to_ascii_uppercase()
            )
        }
        _ => return None,
    };
    Some(tag)
}

/// Whether UTF-16 `units` end with `ascii`, ignoring ASCII case.
fn ends_with_ascii(units: &[u16], ascii: &str) -> bool {
    units
        .len()
        .checked_sub(ascii.len())
        .and_then(|start| units.get(start..))
        .is_some_and(|tail| same_ascii(tail, ascii))
}

/// The last segment of `segments` when the ones before it are `parent` (ASCII case-insensitive).
fn right_under<'a>(segments: &[&'a [u16]], parent: &[&str]) -> Option<&'a [u16]> {
    let (name, above) = segments.split_last()?;
    (above.len() == parent.len() && above.iter().zip(parent).all(|(s, p)| same_ascii(s, p)))
        .then_some(*name)
}

/// Whether UTF-16 `units` spell `ascii`, ignoring ASCII case.
fn same_ascii(units: &[u16], ascii: &str) -> bool {
    units.len() == ascii.len()
        && units.iter().zip(ascii.bytes()).all(|(&unit, byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(facts: &mut Facts, paths: &[&str], add: fn(&mut Facts, &[&[u16]])) {
        for path in paths {
            let segments: Vec<Vec<u16>> = path
                .split('\\')
                .map(|s| s.encode_utf16().collect())
                .collect();
            let refs: Vec<&[u16]> = segments.iter().map(Vec::as_slice).collect();
            add(facts, &refs);
        }
    }

    #[test]
    fn editions_are_the_folders_right_under_skus_sorted() {
        let mut facts = Facts::default();
        add(
            &mut facts,
            &[
                r"Windows\System32\spp\tokens\skus\ServerStandard",
                r"WINDOWS\system32\SPP\Tokens\SKUS\ServerDatacenter",
                r"Windows\System32\spp\tokens\skus",
                r"Windows\System32\spp\tokens\skus\ServerStandard\deeper",
                r"Windows\System32\spp\tokens\other\Professional",
                r"Program Files\spp\tokens\skus\Professional",
            ],
            Facts::add_dir,
        );

        let editions: Vec<&str> = facts.edition.iter().map(String::as_str).collect();
        assert_eq!(editions, ["ServerDatacenter", "ServerStandard"]);
    }

    #[test]
    fn build_and_ubr_are_the_highest_os_kernel_version() {
        let kernel = |version: &str| {
            format!(
                r"Windows\WinSxS\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_{version}_none_0123456789abcdef"
            )
        };
        let mut facts = Facts::default();
        add(
            &mut facts,
            &[
                &kernel("10.0.26100.1742"),
                &kernel("10.0.26100.999"),
                &kernel("10.0.26100.x"),
                &kernel("10.0.26100"),
                &kernel("10.0.26100.99999999999"),
                r"Windows\WinSxS\x86_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.99999.1_none_0",
                r"Windows\WinSxS\wow64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.99999.1_none_0",
                r"Windows\WinSxS\amd64_microsoft-windows-os-kernel-extra_31bf3856ad364e35_10.0.99999.1_none_0",
                r"Windows\WinSxS\Temp\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.99999.1_none_0",
                r"WINDOWS\winsxs\AMD64_Microsoft-Windows-OS-Kernel_31bf3856ad364e35_10.0.26100.2033_none_0",
            ],
            Facts::add_dir,
        );

        assert_eq!(facts.version, Some([10, 0, 26100, 2033]));
    }

    #[test]
    fn languages_are_system32_folders_holding_a_mui_file() {
        let mut facts = Facts::default();
        add(
            &mut facts,
            &[
                r"Windows\System32\en-US\a.dll.mui",
                r"WINDOWS\system32\JA-jp\b.exe.MUI",
                r"Windows\System32\sr-latn-rs\c.mui",
                r"Windows\System32\fr-FR\sub\d.mui",
                r"Windows\System32\it-IT\e.dll",
                r"Windows\System32\en\f.mui",
                r"Windows\System32\english\g.mui",
                r"Windows\System32\e1-US\h.mui",
                r"Windows\System32\de-DEU\i.mui",
                r"Windows\SysWOW64\es-ES\j.mui",
                r"Windows\System32\k.mui",
            ],
            Facts::add_file,
        );

        let languages: Vec<&str> = facts.language.iter().map(String::as_str).collect();
        assert_eq!(languages, ["en-US", "ja-JP", "sr-Latn-RS"]);
    }

    const EDITION: &str = r"Windows\System32\spp\tokens\skus\ServerStandard";
    const KERNEL: &str =
        r"Windows\WinSxS\amd64_microsoft-windows-os-kernel_31bf3856ad364e35_10.0.26100.1742_none_0";
    const MUI: &str = r"Windows\System32\en-US\a.dll.mui";

    fn facts(dirs: &[&str], files: &[&str]) -> Facts {
        let mut facts = Facts::default();
        add(&mut facts, dirs, Facts::add_dir);
        add(&mut facts, files, Facts::add_file);
        facts
    }

    #[test]
    fn the_header_holds_every_fact() -> Result<(), Error> {
        assert_eq!(
            facts(&[EDITION, KERNEL], &[MUI]).header()?,
            Header {
                edition: vec!["ServerStandard".into()],
                build: 26100,
                ubr: 1742,
                language: vec!["en-US".into()],
            }
        );
        Ok(())
    }

    #[test]
    fn a_missing_fact_is_an_error_naming_it() {
        let missing = |facts: Facts| match facts.header() {
            Err(Error::MissingFact(fact)) => Some(fact),
            _ => None,
        };
        assert_eq!(missing(facts(&[KERNEL], &[MUI])), Some("edition"));
        assert_eq!(missing(facts(&[EDITION], &[MUI])), Some("build"));
        assert_eq!(missing(facts(&[EDITION, KERNEL], &[])), Some("language"));
    }
}
