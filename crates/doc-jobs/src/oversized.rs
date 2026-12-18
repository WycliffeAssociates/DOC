//! The finding for a source file that was not read because it is larger than the largest file a document reads (`DOC_MAX_SOURCE_FILE_MIB`, 64 MiB unless the
//! deployment says otherwise; `doc_acquire::DiskRepo`). The file is left out, the document is made without it, and one record per file says which file of which
//! repository it was, how large it is and what the limit is: enough for the people who keep the repository to split the file, or for the people who run the
//! server to raise the limit. The three apps write the same record (DOC from the core, STET and Passages where they read a book).

use doc_lookup::reader::RepoReader;
use serde_json::{json, Value};

const MIB: u64 = 1024 * 1024;

/// A size as a person reads it and as it is: `70.5 MiB (73924608 bytes)`; a whole number of MiB without the fraction (`64 MiB (67108864 bytes)`).
fn size(bytes: u64) -> String {
    if bytes.is_multiple_of(MIB) {
        format!("{} MiB ({bytes} bytes)", bytes / MIB)
    } else {
        // one decimal, by integer arithmetic (tenths of a MiB, rounded down): no float
        let tenths = (u128::from(bytes) * 10 / u128::from(MIB)) as u64;
        format!("{}.{} MiB ({bytes} bytes)", tenths / 10, tenths % 10)
    }
}

/// One record per file of `reader` that was not read for its size and is not in `findings` yet (a repository read for several books, or by the two attempts of a
/// fallback, is reported once), appended to `findings`. `lang` and `resource` say whose text the repository is.
pub fn add(findings: &mut Vec<Value>, lang: &str, resource: &str, repo: &str, reader: &dyn RepoReader) {
    for f in reader.oversized() {
        if findings.iter().any(|x| x["code"] == "source_file_too_large" && x["repo"] == repo && x["file"] == f.path.as_str()) {
            continue;
        }
        let message = doc_l10n::fmt("finding_source_file_too_large", &[("repo", repo.into()), ("file", f.path.as_str().into()), ("size", size(f.bytes).as_str().into()), ("limit", size(f.limit).as_str().into())]);
        findings.push(json!({"code": "source_file_too_large", "severity": "warning", "lang": lang, "resource": resource, "repo": repo, "file": f.path, "bytes": f.bytes, "limit_bytes": f.limit, "message": message}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use doc_lookup::reader::{OversizedFile, ReadError};

    struct Fake(Vec<OversizedFile>);
    impl RepoReader for Fake {
        fn files(&self) -> Vec<String> {
            Vec::new()
        }
        fn read_text(&self, _: &str) -> Result<Option<String>, ReadError> {
            Ok(None)
        }
        fn oversized(&self) -> Vec<OversizedFile> {
            self.0.clone()
        }
    }

    #[test]
    fn sizes_are_written_in_mib_and_in_bytes() {
        assert_eq!(size(64 * MIB), "64 MiB (67108864 bytes)");
        assert_eq!(size(64 * MIB + 1), "64.0 MiB (67108865 bytes)");
        assert_eq!(size(73_924_608), "70.5 MiB (73924608 bytes)");
        assert_eq!(size(200), "0.0 MiB (200 bytes)");
        assert_eq!(size(u64::MAX), "17592186044415.9 MiB (18446744073709551615 bytes)");
    }

    #[test]
    fn one_record_per_file_names_the_file_its_size_and_the_limit_and_is_not_repeated() {
        let reader = Fake(vec![OversizedFile { path: "66-REV.usfm".into(), bytes: 73_924_608, limit: 64 * MIB }]);
        let mut findings = Vec::new();
        add(&mut findings, "en", "ulb", "https://example.invalid/en_ulb", &reader);
        add(&mut findings, "en", "ulb", "https://example.invalid/en_ulb", &reader);
        assert_eq!(findings.len(), 1, "{findings:?}");
        let f = &findings[0];
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["lang"].as_str(), f["resource"].as_str()), (Some("source_file_too_large"), Some("warning"), Some("en"), Some("ulb")));
        assert_eq!((f["file"].as_str(), f["bytes"].as_u64(), f["limit_bytes"].as_u64()), (Some("66-REV.usfm"), Some(73_924_608), Some(64 * MIB)));
        assert_eq!(
            f["message"],
            "https://example.invalid/en_ulb: the file 66-REV.usfm is 70.5 MiB (73924608 bytes), larger than the largest file that is read, 64 MiB (67108864 bytes). It was not read and the document is made without it. Split the file in the repository, or raise DOC_MAX_SOURCE_FILE_MIB on the server."
        );
        // the same file name in another repository is another file
        add(&mut findings, "fr", "f10", "https://example.invalid/fr_f10", &reader);
        assert_eq!(findings.len(), 2);
        // a reader that left nothing out adds nothing
        add(&mut findings, "en", "ulb", "https://example.invalid/other", &Fake(Vec::new()));
        assert_eq!(findings.len(), 2);
    }
}
