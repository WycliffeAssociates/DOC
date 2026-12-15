//! The zip container: every part deflated, in the order given.

use crate::error::DocxError;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// XML 1.0's `Char`: #x9, #xA, #xD, #x20-#xD7FF, #xE000-#xFFFD, #x10000-#x10FFFF. Word refuses a part that holds any other character ("illegal XML character"). A Rust `char` is never a
/// surrogate, so what is left out here is the C0 controls except tab, line feed and carriage return, and U+FFFE and U+FFFF.
pub fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// `text` without the characters XML 1.0 cannot hold (borrowed, byte for byte, when it holds none), and the ones that were left out with how many of each.
pub fn without_non_xml_chars(text: &str) -> (Cow<'_, str>, BTreeMap<char, usize>) {
    if text.chars().all(is_xml_char) {
        return (Cow::Borrowed(text), BTreeMap::new());
    }
    let mut left_out: BTreeMap<char, usize> = BTreeMap::new();
    let kept: String = text
        .chars()
        .filter(|&c| {
            let keep = is_xml_char(c);
            if !keep {
                *left_out.entry(c).or_default() += 1;
            }
            keep
        })
        .collect();
    (Cow::Owned(kept), left_out)
}

fn is_xml_part(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels")
}

/// The XML parts the package writer took characters out of: the part's name and each character with how many were taken.
pub type LeftOut = Vec<(String, BTreeMap<char, usize>)>;

/// The zip of the parts, and, for each XML part that held a character XML 1.0 cannot hold, the part's name and the characters left out of it (with how many). Every text that reaches
/// the writer is escaped by [`crate::base::escape`], and the product reads its source text cleaned (the findings say which file), so this finds nothing in a normal run: it is the
/// one place every XML part of every package passes, so that no route a character could take (a title, a name, a link, a style) can produce a file Word cannot open. A part with none
/// of them is written byte for byte as it was given.
pub fn zip_files_checked(files: &[(String, Vec<u8>)]) -> Result<(Vec<u8>, LeftOut), DocxError> {
    let mut left_out: LeftOut = Vec::new();
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in files {
        let data: Cow<[u8]> = match std::str::from_utf8(data) {
            Ok(text) if is_xml_part(name) => match without_non_xml_chars(text) {
                (Cow::Borrowed(_), _) => Cow::Borrowed(data.as_slice()),
                (Cow::Owned(clean), removed) => {
                    left_out.push((name.clone(), removed));
                    Cow::Owned(clean.into_bytes())
                }
            },
            _ => Cow::Borrowed(data.as_slice()),
        };
        z.start_file(name, opts).map_err(|e| DocxError::render(format!("zip: {name}: {e}")))?;
        z.write_all(&data).map_err(|e| DocxError::render(format!("zip: {name}: {e}")))?;
    }
    let cursor = z.finish().map_err(|e| DocxError::render(format!("zip: {e}")))?;
    Ok((cursor.into_inner(), left_out))
}

pub fn zip_files(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, DocxError> {
    zip_files_checked(files).map(|(bytes, _)| bytes)
}

/// The parts of a package, in archive order (to compare two packages part by part: the container's own bytes depend on the deflate implementation).
pub fn read_parts(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, DocxError> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| DocxError::render(format!("not a zip archive: {e}")))?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| DocxError::render(format!("zip entry {i}: {e}")))?;
        let name = f.name().map(|n| n.to_string()).map_err(|e| DocxError::render(format!("zip entry {i}: name: {e}")))?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| DocxError::render(format!("zip entry {name}: {e}")))?;
        out.push((name, data));
    }
    Ok(out)
}
