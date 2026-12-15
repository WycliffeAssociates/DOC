//! `ensure_no_chapter_labels` (DOC's `parsing.py`): the `\cl` lines come out of the book before it is split into chapters, unless the request asks for chapter
//! labels. This is not a repair of the source (a chapter label is a label, not a defect); it was kept out of `usfm_fixes` so that module could become a test-only oracle.

use std::sync::LazyLock;

use fancy_regex::Regex;

static CHAPTER_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\cl[^\S\n]+\S[^\n]*").unwrap_or_else(|e| panic!("bad built-in pattern: {e}")));

/// Every `\cl` line removed (the text of the line, not its newline), as Python's `ensure_no_chapter_labels` does, with one difference: the whitespace after `\cl` stays
/// on the same line. Python's `\cl\s+` also matched the line break, so a `\cl` with no label took the next line with it (a verse could go).
/// A `\cl` with no label is left as it is: there is nothing to remove, and the line after it is the source's text.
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
}
