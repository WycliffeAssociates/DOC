//! Source files with characters a Word file cannot hold (XML 1.0 does not allow them, Word refuses a file that has one): what was taken out of the text, and the finding that says where.
//!
//! The product reads each source file (a Translation Notes article, a USFM file, a Translation Words article) as text; a character outside XML 1.0's `Char` set (the C0 controls but
//! tab, line feed and carriage return, U+FFFE, U+FFFF) is left out before the text is read any further, so every output (the Word file, the PDF, the web page) is made from the same text. The
//! character is **left out**, not replaced: a control character has no glyph, and a replacement character would print a mark inside the translation. Nothing else of the text is changed. A
//! Russian note had a form feed (U+000C) between two of its lines, which made a Luke document Word could not open (data/doc-rs-docx-illegal-xml-char/report.md).
//!
//! The finding `xml_character_removed` (info, `origin` `source`, one per file) names the file and the characters, so the owner of the resource can fix it: `lang`, `resource`, `repo`, `file`,
//! `count`, `characters` (`code_point`, `name`, `count`) and the sentence in `message` and `detail`.

use std::collections::BTreeMap;

use serde_json::{json, Value};

/// How many files are told one by one; the rest are one more record with their number.
pub const MAX_FILES_TOLD: usize = 10;

/// One source file the text of which had characters taken out.
#[derive(Clone, Debug)]
pub struct CleanedFile {
    pub lang: String,
    pub resource: String,
    pub repo: String,
    pub file: String,
    pub removed: BTreeMap<char, usize>,
}

const C0_NAMES: [&str; 32] = [
    "NULL", "START OF HEADING", "START OF TEXT", "END OF TEXT", "END OF TRANSMISSION", "ENQUIRY", "ACKNOWLEDGE", "BELL", "BACKSPACE", "CHARACTER TABULATION", "LINE FEED", "LINE TABULATION", "FORM FEED",
    "CARRIAGE RETURN", "SHIFT OUT", "SHIFT IN", "DATA LINK ESCAPE", "DEVICE CONTROL ONE", "DEVICE CONTROL TWO", "DEVICE CONTROL THREE", "DEVICE CONTROL FOUR", "NEGATIVE ACKNOWLEDGE",
    "SYNCHRONOUS IDLE", "END OF TRANSMISSION BLOCK", "CANCEL", "END OF MEDIUM", "SUBSTITUTE", "ESCAPE", "INFORMATION SEPARATOR FOUR", "INFORMATION SEPARATOR THREE", "INFORMATION SEPARATOR TWO",
    "INFORMATION SEPARATOR ONE",
];

/// The Unicode name of a character this module removes (the C0 controls, and the two non-characters).
pub fn char_name(c: char) -> &'static str {
    match c as u32 {
        n @ 0..=0x1f => C0_NAMES[n as usize],
        0xfffe => "NONCHARACTER (U+FFFE)",
        0xffff => "NONCHARACTER (U+FFFF)",
        _ => "CHARACTER",
    }
}

/// `U+000C FORM FEED x1, U+0000 NULL x2`.
fn list(removed: &BTreeMap<char, usize>) -> String {
    removed.iter().map(|(c, n)| format!("U+{:04X} {} x{n}", *c as u32, char_name(*c))).collect::<Vec<_>>().join(", ")
}

fn characters(removed: &BTreeMap<char, usize>) -> Vec<Value> {
    removed.iter().map(|(c, n)| json!({"code_point": format!("U+{:04X}", *c as u32), "name": char_name(*c), "count": n})).collect()
}

/// One info finding for each of the first [`MAX_FILES_TOLD`] files, then one for all the others together; none when nothing was taken out.
pub fn findings(cleaned: &[CleanedFile]) -> Vec<Value> {
    let mut out: Vec<Value> = cleaned
        .iter()
        .take(MAX_FILES_TOLD)
        .map(|c| {
            let count: usize = c.removed.values().sum();
            let message = doc_l10n::fmt(
                "finding_source_xml_chars_removed",
                &[("file", c.file.as_str().into()), ("repo", c.repo.as_str().into()), ("count", count.to_string().as_str().into()), ("characters", list(&c.removed).as_str().into())],
            );
            json!({
                "code": "xml_character_removed", "severity": "info", "origin": "source", "lang": c.lang, "resource": c.resource, "repo": c.repo, "file": c.file,
                "count": count, "characters": characters(&c.removed), "message": message, "detail": message,
            })
        })
        .collect();
    if cleaned.len() > MAX_FILES_TOLD {
        let rest = &cleaned[MAX_FILES_TOLD..];
        let mut all: BTreeMap<char, usize> = BTreeMap::new();
        for c in rest {
            for (ch, n) in &c.removed {
                *all.entry(*ch).or_default() += n;
            }
        }
        let count: usize = all.values().sum();
        let message = doc_l10n::fmt(
            "finding_source_xml_chars_removed_more",
            &[("files", rest.len().to_string().as_str().into()), ("count", count.to_string().as_str().into()), ("characters", list(&all).as_str().into())],
        );
        out.push(json!({"code": "xml_character_removed", "severity": "info", "origin": "source", "files": rest.len(), "count": count, "characters": characters(&all), "message": message, "detail": message}));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(file: &str, c: char, n: usize) -> CleanedFile {
        CleanedFile { lang: "ru".into(), resource: "tn".into(), repo: "https://example.org/ru_tn".into(), file: file.into(), removed: [(c, n)].into_iter().collect() }
    }

    #[test]
    fn a_file_with_a_form_feed_is_told_with_its_name_and_the_character() {
        let f = findings(&[one("luk/01/03.md", '\u{c}', 1)]);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0]["code"].as_str(), f[0]["severity"].as_str(), f[0]["origin"].as_str(), f[0]["file"].as_str()), (Some("xml_character_removed"), Some("info"), Some("source"), Some("luk/01/03.md")));
        assert_eq!(f[0]["characters"][0]["code_point"], "U+000C");
        assert_eq!(f[0]["characters"][0]["name"], "FORM FEED");
        let m = f[0]["message"].as_str().unwrap();
        assert!(m.contains("luk/01/03.md") && m.contains("https://example.org/ru_tn") && m.contains("U+000C FORM FEED x1"), "{m}");
        assert!(!m.contains('{'), "every placeholder is filled: {m}");
    }

    #[test]
    fn nothing_taken_out_is_no_finding_and_a_long_list_is_cut_to_ten_and_one_more() {
        assert!(findings(&[]).is_empty());
        let many: Vec<CleanedFile> = (0..13).map(|i| one(&format!("luk/01/{i:02}.md"), '\u{0}', 2)).collect();
        let f = findings(&many);
        assert_eq!(f.len(), 11);
        assert_eq!((f[10]["files"].as_u64(), f[10]["count"].as_u64()), (Some(3), Some(6)));
        assert!(!f[10]["message"].as_str().unwrap().contains('{'));
    }

    #[test]
    fn the_names_are_the_standard_ones() {
        assert_eq!(char_name('\u{0}'), "NULL");
        assert_eq!(char_name('\u{c}'), "FORM FEED");
        assert_eq!(char_name('\u{1f}'), "INFORMATION SEPARATOR ONE");
        assert_eq!(C0_NAMES.len(), 32);
    }
}
