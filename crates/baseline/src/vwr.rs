//! VanillaWindowsReference CSV (`Get-ChildItem` export of a clean install, files only).

use std::io::Read;

use crate::{Builder, Error};

/// Root files the VWR author adds while collecting; never part of Windows.
const RESEARCH_ARTIFACTS: [&str; 2] = ["PsExec_IgnoreThisFile_ResearchTool.exe", "test.csv"];

/// Adds every `C:\` file in the CSV to `builder`, and each of its folders as a directory: the
/// CSV lists files only, so a folder exists when a file is under it (ADR 0028).
pub(crate) fn read(csv: impl Read, builder: &mut Builder) -> Result<(), Error> {
    let mut reader = csv::Reader::from_reader(csv);
    let full_name = reader
        .headers()?
        .iter()
        .position(|h| h.trim_start_matches('\u{feff}') == "FullName")
        .ok_or(Error::NoFullNameColumn)?;
    for record in reader.records() {
        let record = record?;
        let Some(path) = record.get(full_name).and_then(|f| f.strip_prefix(r"C:\")) else {
            continue;
        };
        if RESEARCH_ARTIFACTS.contains(&path) {
            continue;
        }
        let segments: Vec<Vec<u16>> = path
            .split('\\')
            .map(|s| s.encode_utf16().collect())
            .collect();
        let refs: Vec<&[u16]> = segments.iter().map(Vec::as_slice).collect();
        for end in 1..refs.len() {
            builder.add_dir(refs.get(..end).unwrap_or_default());
        }
        builder.add_file(&refs);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The keys `read` gives a fresh builder.
    fn keys(csv: impl Read) -> Result<BTreeSet<Vec<u16>>, Error> {
        let mut builder = Builder::default();
        read(csv, &mut builder)?;
        Ok(builder.keys)
    }

    const CSV: &str = r#""DirectoryName","Name","FullName","Length"
"C:\","PsExec_IgnoreThisFile_ResearchTool.exe","C:\PsExec_IgnoreThisFile_ResearchTool.exe","1"
"C:\","test.csv","C:\test.csv","1"
"C:\Windows","notepad.exe","C:\Windows\notepad.exe","1"
"C:\Users\alice","a, b.txt","C:\Users\alice\a, b.txt","1"
"C:\Users\bob","a, b.txt","C:\Users\bob\a, b.txt","1"
"D:\x","y","D:\x\y","1"
"#;

    #[test]
    fn reads_full_names_under_c_and_skips_research_artifacts() -> Result<(), Error> {
        let shown: Vec<String> = keys(CSV.as_bytes())?
            .iter()
            .map(|k| String::from_utf16_lossy(k).replace('\0', "␀"))
            .collect();

        assert_eq!(shown, [r"USERS\␀USER\A, B.TXT", r"WINDOWS\NOTEPAD.EXE"]);
        Ok(())
    }

    #[test]
    fn finds_full_name_by_header_and_rejects_csv_without_it() -> Result<(), Error> {
        let reordered = "\u{feff}\"FullName\",\"Name\"\n\"C:\\Windows\\a.exe\",\"a.exe\"\n";
        let shown: Vec<String> = keys(reordered.as_bytes())?
            .iter()
            .map(|k| String::from_utf16_lossy(k))
            .collect();
        assert_eq!(shown, [r"WINDOWS\A.EXE"]);

        let without = "\"DirectoryName\",\"Name\"\n\"C:\\Windows\",\"a.exe\"\n";
        assert!(matches!(
            keys(without.as_bytes()),
            Err(Error::NoFullNameColumn)
        ));
        Ok(())
    }
}
