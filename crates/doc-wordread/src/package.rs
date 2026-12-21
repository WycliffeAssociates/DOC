//! The package: the zip, the main document part, and the paragraph styles (python-docx's `Document(path)`).

use std::io::Read;

use crate::finding::{Finding, ReadError, Severity};
use crate::xml::{attr, is_w, W};

/// An unpacked part larger than this is refused (a zip bomb, or a file that is not a word list). A word list of a hundred thousand rows is a document part of about fifty
/// megabytes of XML; the parse tree of a part is many times its size, so the limit is what a real list needs and no more.
pub const LIMIT: u64 = 128 * 1024 * 1024;
/// A package with more entries than this is refused: a Word file has a few dozen.
pub const MAX_ENTRIES: usize = 10_000;
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_DOCUMENT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

pub struct Package {
    archive: zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
}

impl Package {
    pub fn open(bytes: &[u8]) -> Result<Package, ReadError> {
        let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).map_err(|e| ReadError::NotZip(e.to_string()))?;
        if archive.len() > MAX_ENTRIES {
            return Err(ReadError::NotZip(format!("the archive has {} entries, more than the {MAX_ENTRIES} a Word file can have", archive.len())));
        }
        Ok(Package { archive })
    }

    pub fn part(&mut self, name: &str) -> Result<Option<String>, ReadError> {
        self.part_within(name, LIMIT)
    }

    /// [`Package::part`] with the limit given: the size the archive declares is checked before anything is unpacked, and the unpacking stops at the limit whatever the archive declares.
    pub fn part_within(&mut self, name: &str, limit: u64) -> Result<Option<String>, ReadError> {
        let file = match self.archive.by_name(name) {
            Ok(f) => f,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(ReadError::NotZip(format!("{name}: {e}"))),
        };
        if file.size() > limit {
            return Err(ReadError::TooLarge { part: name.to_string(), limit });
        }
        let mut text = String::new();
        let mut limited = file.take(limit + 1);
        limited.read_to_string(&mut text).map_err(|e| ReadError::Xml { part: name.to_string(), message: e.to_string() })?;
        if text.len() as u64 > limit {
            return Err(ReadError::TooLarge { part: name.to_string(), limit });
        }
        Ok(Some(text))
    }

    /// The target of the first relationship of `rels` (a `.rels` part) with this type, as a package path relative to `base`.
    fn target(&mut self, rels: &str, rel_type: &str, base: &str) -> Result<Option<String>, ReadError> {
        let Some(text) = self.part(rels)? else { return Ok(None) };
        let doc = roxmltree::Document::parse(&text).map_err(|e| ReadError::Xml { part: rels.to_string(), message: e.to_string() })?;
        for n in doc.root_element().children().filter(|n| n.is_element() && n.tag_name().namespace() == Some(REL_NS) && n.tag_name().name() == "Relationship") {
            if n.attribute("Type") == Some(rel_type) {
                let Some(target) = n.attribute("Target") else { continue };
                return Ok(Some(match target.strip_prefix('/') {
                    Some(abs) => abs.to_string(),
                    None => format!("{base}{target}"),
                }));
            }
        }
        Ok(None)
    }

    /// The main document part's path (`word/document.xml` unless the package says otherwise) and its XML text.
    pub fn main_document(&mut self) -> Result<(String, String), ReadError> {
        let path = self.target("_rels/.rels", OFFICE_DOCUMENT, "")?.unwrap_or_else(|| "word/document.xml".to_string());
        match self.part(&path)? {
            Some(t) => Ok((path, t)),
            None => Err(ReadError::MissingPart(path)),
        }
    }

    /// The styles part of the main document, parsed.
    pub fn styles(&mut self, main_path: &str) -> Result<Option<Styles>, ReadError> {
        let (dir, file) = main_path.rsplit_once('/').map_or(("", main_path), |(d, f)| (d, f));
        let rels = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
        let base = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let path = self.target(&rels, STYLES, &base)?.unwrap_or_else(|| format!("{base}styles.xml"));
        let Some(text) = self.part(&path)? else { return Ok(None) };
        Ok(Some(Styles::parse(&path, &text)?))
    }
}

struct StyleRow {
    id: Option<String>,
    kind: String,
    default: bool,
    name: Option<String>,
}

/// python-docx's `Styles`: lookup by id and type, and the default style of a type.
pub struct Styles {
    rows: Vec<StyleRow>,
    pub findings: Vec<Finding>,
}

/// python-docx's `BabelFish.internal2ui`: the names Word stores in lower case are shown as the user interface shows them.
fn ui_name(internal: &str) -> String {
    const ALIASES: [(&str, &str); 12] = [
        ("caption", "Caption"),
        ("footer", "Footer"),
        ("header", "Header"),
        ("heading 1", "Heading 1"),
        ("heading 2", "Heading 2"),
        ("heading 3", "Heading 3"),
        ("heading 4", "Heading 4"),
        ("heading 5", "Heading 5"),
        ("heading 6", "Heading 6"),
        ("heading 7", "Heading 7"),
        ("heading 8", "Heading 8"),
        ("heading 9", "Heading 9"),
    ];
    ALIASES.iter().find(|(i, _)| *i == internal).map_or_else(|| internal.to_string(), |(_, u)| (*u).to_string())
}

impl Styles {
    fn parse(path: &str, text: &str) -> Result<Styles, ReadError> {
        let doc = roxmltree::Document::parse(text).map_err(|e| ReadError::Xml { part: path.to_string(), message: e.to_string() })?;
        let mut rows = Vec::new();
        let mut findings = Vec::new();
        for s in doc.root_element().children().filter(|n| is_w(*n, "style")) {
            let default = match attr(s, "default") {
                None => false,
                Some("1" | "true" | "on") => true,
                Some("0" | "false" | "off") => false,
                Some(other) => {
                    findings.push(Finding::new("style_flag_unreadable", Severity::Warning, format!("w:default={other:?} on a style is not an on/off value; read as off"), Some(path.to_string())));
                    false
                }
            };
            let name = s.children().find(|n| is_w(*n, "name")).and_then(|n| attr(n, "val")).map(ui_name);
            rows.push(StyleRow { id: attr(s, "styleId").map(str::to_string), kind: attr(s, "type").unwrap_or("paragraph").to_string(), default, name });
        }
        Ok(Styles { rows, findings })
    }

    /// `paragraph.style.name`: the paragraph's own style by id; the default paragraph style when it has none, or names one the styles part lacks.
    /// The outer `Option` is "a style was found"; the inner is its name (a style may have none). The flag says the id was not found.
    pub fn paragraph_style_name(&self, style_id: Option<&str>) -> (Option<Option<String>>, bool) {
        let default = || self.rows.iter().find(|r| r.kind == "paragraph" && r.default).map(|r| r.name.clone());
        match style_id {
            None => (default(), false),
            Some(id) => match self.rows.iter().find(|r| r.id.as_deref() == Some(id)) {
                Some(r) if r.kind == "paragraph" => (Some(r.name.clone()), false),
                _ => (default(), true),
            },
        }
    }
}

/// The `w:pStyle` id of a paragraph.
pub fn paragraph_style_id<'a>(p: roxmltree::Node<'a, 'a>) -> Option<&'a str> {
    let ppr = p.children().find(|n| is_w(*n, "pPr"))?;
    let ps = ppr.children().find(|n| is_w(*n, "pStyle"))?;
    attr(ps, "val")
}

pub fn check_root(part: &str, doc: &roxmltree::Document<'_>) -> Result<(), ReadError> {
    let root = doc.root_element();
    if root.tag_name().namespace() == Some(W) && root.tag_name().name() == "document" {
        Ok(())
    } else {
        Err(ReadError::NotWordprocessingMl { part: part.to_string(), root: format!("{{{}}}{}", root.tag_name().namespace().unwrap_or(""), root.tag_name().name()) })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::io::Write;

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in entries {
                z.start_file(*name, o).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn a_part_larger_than_the_limit_is_refused_and_one_at_the_limit_is_read() {
        // a megabyte of one letter is a few kilobytes of archive: the size is what the limit is about
        let big = vec![b'a'; 1_000_000];
        let mut p = Package::open(&zip_of(&[("word/document.xml", &big), ("small.xml", b"<a/>")])).unwrap();
        assert_eq!(p.part_within("word/document.xml", 999_999), Err(ReadError::TooLarge { part: "word/document.xml".into(), limit: 999_999 }));
        assert_eq!(p.part_within("word/document.xml", 1_000_000).unwrap().map(|t| t.len()), Some(1_000_000));
        assert_eq!(p.part("small.xml").unwrap().as_deref(), Some("<a/>"));
    }

    #[test]
    fn the_limit_is_what_a_real_word_list_needs_and_far_under_the_old_one() {
        // a part of 100 000 rows is about fifty megabytes: it must be read
        assert!(LIMIT >= 64 * 1024 * 1024 && LIMIT <= 256 * 1024 * 1024);
    }

    #[test]
    fn an_archive_of_thousands_of_entries_is_refused() {
        let names: Vec<String> = (0..MAX_ENTRIES + 1).map(|i| format!("e{i}")).collect();
        let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        let r = Package::open(&zip_of(&entries));
        assert!(matches!(r, Err(ReadError::NotZip(m)) if m.contains("entries")));
        let ok: Vec<(&str, &[u8])> = entries.iter().take(MAX_ENTRIES).copied().collect();
        assert!(Package::open(&zip_of(&ok)).is_ok());
    }
}
