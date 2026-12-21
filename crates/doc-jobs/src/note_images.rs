//! The note for a picture in a note that the document does not carry: the finding `note_image_left_out`.
//!
//! A note's markdown can name a picture (`![concept](ADDRESS)`); the HTML has an `<img src="ADDRESS">`, the address as written (raw HTML in a note is escaped to text and never
//! becomes an `<img>`). The Word file does not carry any picture of a note (the writer has none). The PDF engines load nothing the document names (not a network address, not a
//! local file: `pdf.rs`), so only a `data:` picture is drawn. The picture is left out and the person is told, once per document: a count and up to [`MAX_EXAMPLES`] examples, each
//! with the address as written (trimmed to [`MAX_ADDRESS_CHARS`]) and where it can be seen (the book and the nearest heading before it).
//!
//! * Translation Notes are a special case: their link pass turns `![alt](https://...)` into the plain text `![alt]` (the address is dropped, as DOC's Python did), so the HTML
//!   has no `<img>` for it. That residue (`![alt]` in the text of a part, no `(` after it) is counted too; its example is the text as it stands (`![alt]`), the address is not kept.
//! * Info, no `origin`, no language. The findings never block and the document is not changed by this: the words around the picture are as they were.
//! * Only a real `<img>` of the parts is counted. A note without a picture gives nothing.

use serde_json::{json, Value};

/// The most examples the sentence names; the rest are counted.
pub const MAX_EXAMPLES: usize = 3;
/// The longest address shown; a longer one is cut and ends with `…`.
pub const MAX_ADDRESS_CHARS: usize = 80;
/// The longest heading shown as the place.
const MAX_PLACE_CHARS: usize = 60;

/// The output the pictures are left out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// The Word file: no picture of a note is carried.
    Word,
    /// The PDF: a `data:` picture is drawn, every other address is not loaded.
    Pdf,
}

impl Output {
    fn name(self) -> &'static str {
        match self {
            Output::Word => "Word file",
            Output::Pdf => "PDF",
        }
    }
    fn leaves_out(self, src: &str) -> bool {
        match self {
            Output::Word => true,
            Output::Pdf => !src.trim_start().get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")),
        }
    }
}

/// One picture that is left out: its address as written and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub src: String,
    pub place: String,
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&#39;", "'").replace("&amp;", "&")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    unescape(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// The value of attribute `name` in the text of one start tag (`<img ...>`), double-quoted, single-quoted or bare.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[at + name.len()..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let v = rest[1..].trim_start();
        return Some(match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").to_string(),
            _ => v.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").trim_end_matches('/').to_string(),
        });
    }
    None
}

/// The `![alt]` residue of a markdown picture in a piece of text (see the module): the text from `![` to the next `]`, when no `(` follows it. HTML escapes are read.
fn residues(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("![") {
        let after = &rest[at + 2..];
        let Some(end) = after.find(']') else { break };
        let alt = &after[..end];
        let next = &after[end + 1..];
        if !alt.contains('\n') && !alt.contains('<') && !next.starts_with('(') {
            out.push(format!("![{}]", unescape(alt)));
        }
        rest = next;
    }
    out
}

/// The pictures of one part's HTML that the output leaves out, in order. `book` is the part's book name (may be empty).
pub fn pictures_in(content: &str, book: &str, output: Output) -> Vec<Left> {
    let lower = content.to_ascii_lowercase();
    let place_of = |heading: &str| match (book.is_empty(), heading.is_empty()) {
        (false, false) => format!("{book}, {heading}"),
        (false, true) => book.to_string(),
        (true, false) => heading.to_string(),
        (true, true) => String::new(),
    };
    let mut found = Vec::new();
    let mut heading = String::new();
    let mut seg_start = 0;
    let mut pos = 0;
    while pos < lower.len() {
        let Some(rel) = lower[pos..].find('<') else { break };
        let start = pos + rel;
        // the text before this tag
        for src in residues(&content[seg_start..start]) {
            found.push(Left { src, place: place_of(&heading) });
        }
        let rest = &lower[start..];
        let is_img = rest.starts_with("<img") && rest[4..].starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>');
        let is_heading = rest.len() > 2 && rest.starts_with("<h") && rest.as_bytes()[2].is_ascii_digit() && rest[3..].starts_with(|c: char| c.is_whitespace() || c == '>');
        let Some(close) = rest.find('>') else {
            seg_start = content.len();
            break;
        };
        if is_img {
            let tag = &content[start..start + close + 1];
            let src = unescape(attribute(tag, "src").unwrap_or_default().as_str());
            if output.leaves_out(&src) {
                found.push(Left { src, place: place_of(&heading) });
            }
        } else if is_heading {
            let tail = &lower[start + close + 1..];
            if let Some(end) = tail.find("</h") {
                heading = cut(&strip_tags(&content[start + close + 1..start + close + 1 + end]), MAX_PLACE_CHARS);
            }
        }
        pos = start + close + 1;
        seg_start = pos;
    }
    if seg_start < content.len() && !content[seg_start..].contains('<') {
        for src in residues(&content[seg_start..]) {
            found.push(Left { src, place: place_of(&heading) });
        }
    }
    found
}

/// The finding for a document whose parts (`content` and `book_name` of each) carry pictures the output leaves out; `None` when there is none.
pub fn finding(parts: &Value, output: Output) -> Option<Value> {
    let list = parts.as_array()?;
    let mut all: Vec<Left> = Vec::new();
    for p in list {
        let Some(content) = p.get("content").and_then(Value::as_str) else { continue };
        all.extend(pictures_in(content, p.get("book_name").and_then(Value::as_str).unwrap_or(""), output));
    }
    finding_of(&all, output)
}

/// The same for a whole HTML document (DOC's own HTML that the PDF engine is given when the PDF is not made in the docx's look): no book is known.
pub fn finding_in_html(html: &str, output: Output) -> Option<Value> {
    finding_of(&pictures_in(html, "", output), output)
}

fn finding_of(all: &[Left], output: Output) -> Option<Value> {
    if all.is_empty() {
        return None;
    }
    let shown: Vec<String> = all
        .iter()
        .take(MAX_EXAMPLES)
        .map(|l| {
            let address = cut(&l.src, MAX_ADDRESS_CHARS);
            if l.place.is_empty() {
                address
            } else {
                doc_l10n::fmt("finding_note_image_left_out_example", &[("address", address.as_str().into()), ("place", l.place.as_str().into())])
            }
        })
        .collect();
    let mut examples = shown.join("; ");
    if all.len() > MAX_EXAMPLES {
        examples = doc_l10n::fmt("finding_note_image_left_out_more", &[("examples", examples.as_str().into()), ("count", (all.len() - MAX_EXAMPLES).to_string().as_str().into())]);
    }
    let message = doc_l10n::fmt("finding_note_image_left_out", &[("count", all.len().to_string().as_str().into()), ("output", output.name().into()), ("examples", examples.as_str().into())]);
    // `count` and `examples` (strings) are the shape the page reads for a summarised finding (`findings_summary`)
    Some(json!({"code": "note_image_left_out", "severity": "info", "count": all.len(), "examples": shown, "message": message}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_markdown_image_is_found_with_its_address_as_written_and_its_place() {
        let md = doc_md::markdown::to_html("A concept:\n\n![concept](https://h.example/a.png?x=1&y=2)\n");
        let html = format!("<h2>Luke 1:5</h2>{md}");
        let got = pictures_in(&html, "Luke", Output::Pdf);
        assert_eq!(got, vec![Left { src: "https://h.example/a.png?x=1&y=2".into(), place: "Luke, Luke 1:5".into() }]);
    }

    #[test]
    fn the_pdf_draws_a_data_picture_and_the_word_file_carries_none() {
        let html = "<p><img src=\"data:image/png;base64,AAAA\" alt=\"a\" /> <img src='x.png'></p>";
        assert_eq!(pictures_in(html, "", Output::Pdf).iter().map(|l| l.src.as_str()).collect::<Vec<_>>(), vec!["x.png"]);
        assert_eq!(pictures_in(html, "", Output::Word).len(), 2);
    }

    #[test]
    fn text_that_looks_like_a_tag_is_not_a_picture() {
        // raw HTML in a note is escaped by the markdown engine; `<image>` and `<imgx>` are not `<img>`
        let md = doc_md::markdown::to_html("<img src=\"/etc/hostname\"> and <image src=x>");
        assert!(pictures_in(&md, "", Output::Word).is_empty(), "{md}");
        assert!(pictures_in("<imgx src=a><p>x</p>", "", Output::Word).is_empty());
    }

    #[test]
    fn many_pictures_are_one_finding_with_a_count_and_three_examples_and_long_addresses_are_cut() {
        let long = format!("https://h.example/{}", "a".repeat(200));
        let content: String = (0..5).map(|i| format!("<p><img src=\"{long}{i}\"></p>")).collect();
        let parts = json!([{"content": content, "book_name": "Jude"}]);
        let f = finding(&parts, Output::Word).unwrap();
        assert_eq!((f["code"].as_str(), f["severity"].as_str(), f["count"].as_u64()), (Some("note_image_left_out"), Some("info"), Some(5)));
        assert_eq!(f["examples"].as_array().unwrap().len(), 3);
        let m = f["message"].as_str().unwrap();
        assert!(m.starts_with("5 pictures") || m.contains("5 picture"), "{m}");
        assert!(m.contains("Word file") && m.contains("and 2 more") && m.contains('…') && m.contains("Jude"), "{m}");
        assert!(m.len() < 700, "{} bytes: {m}", m.len());
    }

    #[test]
    fn the_residue_of_a_picture_in_translation_notes_is_found_and_ordinary_brackets_are_not() {
        // the notes' link pass leaves `![alt]` for `![alt](https://...)`
        let html = "<h2>Jude 1:3</h2><p class=\"indented\">![a concept]</p><p>see [1] and ![x](y) and a ! [b] and Hello!</p>";
        assert_eq!(pictures_in(html, "Jude", Output::Word), vec![Left { src: "![a concept]".into(), place: "Jude, Jude 1:3".into() }]);
        assert_eq!(pictures_in("<p>![a &amp; b]</p>", "", Output::Pdf)[0].src, "![a & b]");
        assert!(pictures_in("<p>no picture! [really]</p>", "", Output::Pdf).is_empty());
    }

    #[test]
    fn no_picture_no_finding() {
        assert!(finding(&json!([{"content": "<h2>t</h2><p>words &amp; more</p>", "book_name": "Jude"}]), Output::Pdf).is_none());
        assert!(finding(&json!([]), Output::Word).is_none());
        assert!(finding_in_html("<html><body><p>x</p></body></html>", Output::Pdf).is_none());
    }
}
