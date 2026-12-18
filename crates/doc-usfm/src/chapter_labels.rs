//! `ensure_no_chapter_labels` (DOC's `parsing.py`): the `\cl` markers and their labels come out of the book before it is split into chapters, unless the request asks for chapter
//! labels. This is not a repair of the source (a chapter label is a label, not a defect); it was kept out of `usfm_fixes` so that module could become a test-only oracle.

use std::sync::LazyLock;

use fancy_regex::Regex;

/// `\cl`, the white space after it on its line, and its label: the text up to the next marker or the end of the line. The label starts with a character that is neither white
/// space nor a backslash, so a `\cl` with nothing before the next marker has no label.
static CHAPTER_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\cl[^\S\n]+[^\s\\][^\n\\]*").unwrap_or_else(|e| panic!("bad built-in pattern: {e}")));

/// Every `\cl` marker removed with its label, as Python's `ensure_no_chapter_labels` does, with two differences. The whitespace after `\cl` stays on the same line:
/// Python's `\cl\s+` also matched the line break, so a `\cl` with no label took the next line with it (a verse could go). And the label ends at the next marker: Python's
/// `.*` ran to the end of the line, so a `\cl` that shares its line (`\c 1 \cl Chapter 1 \p \v 1 ...`, which USFM allows) took the verse on that line with it.
/// A `\cl` with no label is left as it is: there is nothing to remove, and what follows it is the source's text.
pub fn remove_chapter_labels(usfm: &str) -> String {
    let mut out = String::with_capacity(usfm.len());
    let mut last = 0;
    for m in CHAPTER_LABEL.find_iter(usfm).filter_map(Result::ok) {
        out.push_str(&usfm[last..m.start()]);
        last = m.end();
    }
    out.push_str(&usfm[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_labels_come_out_and_nothing_else_changes() {
        assert_eq!(remove_chapter_labels("\\c 1\n\\cl PASAL 1\n1 Ari\n"), "\\c 1\n\n1 Ari\n");
        assert_eq!(remove_chapter_labels("\\c 1\n\\v 1 Text\n"), "\\c 1\n\\v 1 Text\n");
    }

    #[test]
    fn a_chapter_label_with_no_label_does_not_take_the_next_line_with_it() {
        assert_eq!(remove_chapter_labels("\\c 1\n\\cl\n\\v 1 In the beginning\n"), "\\c 1\n\\cl\n\\v 1 In the beginning\n");
        assert_eq!(remove_chapter_labels("\\c 1\n\\cl   \n\\p\n\\v 1 Text\n"), "\\c 1\n\\cl   \n\\p\n\\v 1 Text\n");
        assert_eq!(remove_chapter_labels("\\c 1\r\n\\cl\r\n\\v 1 Text\r\n"), "\\c 1\r\n\\cl\r\n\\v 1 Text\r\n");
        // a label on the line is still removed, the line after it is kept
        assert_eq!(remove_chapter_labels("\\cl PASAL 1\n\\v 1 Text\n"), "\n\\v 1 Text\n");
    }

    /// SF-8: USFM allows several markers on one line. Only the `\cl` marker and its own label (the text up to the next marker) come out; what follows on the line is the
    /// source's text and stays, the verse included.
    #[test]
    fn a_chapter_label_that_shares_its_line_leaves_the_rest_of_the_line() {
        let src = "\\c 1 \\cl Chapter 1 \\p \\v 1 In the beginning.\n\\v 2 And the earth.\n";
        let out = remove_chapter_labels(src);
        assert_eq!(out, "\\c 1 \\p \\v 1 In the beginning.\n\\v 2 And the earth.\n");
        // the book that is left has both verses
        let model = crate::usfm::parse_book(&format!("\\id GEN\n{out}"));
        let verses: Vec<(&str, &str)> = model.chapters[0].verses.iter().map(|v| (v.label.as_str(), v.text.as_str())).collect();
        assert_eq!(verses, [("1", "In the beginning."), ("2", "And the earth.")]);
        // a label that is the end of its line, after other markers
        assert_eq!(remove_chapter_labels("\\c 2 \\cl Chapter 2\n\\v 1 Text\n"), "\\c 2 \n\\v 1 Text\n");
        // no label before the next marker: nothing to remove
        assert_eq!(remove_chapter_labels("\\c 1 \\cl \\p \\v 1 Text\n"), "\\c 1 \\cl \\p \\v 1 Text\n");
        // `\cls` (a closing paragraph) is another marker
        assert_eq!(remove_chapter_labels("\\cls Grace be with you.\n"), "\\cls Grace be with you.\n");
    }
}
