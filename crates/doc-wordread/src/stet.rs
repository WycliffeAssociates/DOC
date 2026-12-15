//! The STET word list: one table, a row per word entry, three or four cells (`SourceTable`).
//!
//! What `stet/domain/parser.py` takes from it: every table of the body (`doc.tables`), every row (`table.rows`), each row's cells' text (`cell.text`: the
//! paragraphs of the cell joined by a newline), and the paragraphs of the second cell with their paragraph style names.
//!
//! The optional fourth cell has two shapes, not both in one row (the product owner, verified in `stet_tpi.docx`): a comma-delimited list of words or phrases to bold,
//! or fully marked-up `<r>reference</r><v>verse text with <b>bold</b> words</v>` blocks, and then the third cell (the verse list) is ignored for that row.
//! Both shapes can be in one document, row by row. [`Row::column4`] says which a row has.

use std::collections::BTreeMap;

use regex::Regex;
use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::finding::{Finding, ReadError, Severity};
use crate::package::{check_root, paragraph_style_id, Package, Styles};
use crate::xml::{all_text_len, attr, is_w, lost_text, paragraph_text};
use crate::Read;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Para {
    pub text: String,
    /// `paragraph.style.name`; `None` when the document has no default paragraph style to fall back on.
    pub style: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// The text of each cell of the row, as `row.cells` gives them (a cell spanning columns is repeated, as python-docx repeats it).
    pub cells: Vec<String>,
    /// The paragraphs of the second cell.
    pub definition: Vec<Para>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceTable {
    pub tables: Vec<Table>,
}

/// One `<r>reference</r><v>verse markup</v>` block of a fourth cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkedBlock {
    pub reference: String,
    /// The text between `<v>` and `</v>`, stripped, with its `<b>` markup as written.
    pub verse_markup: String,
}

/// What the fourth cell of a row says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Column4 {
    /// No fourth cell, or an empty one.
    Absent,
    /// The words or phrases to bold, as the Python parser splits them (`text.split(",")`, each stripped; empty items kept).
    BoldList { phrases: Vec<String> },
    /// The cell starts with `<r>`: explicit blocks, and the third cell of the row is ignored.
    Marked { blocks: Vec<MarkedBlock> },
}

fn block_pattern() -> Option<Regex> {
    Regex::new(r"(?s)<r>(.*?)</r>\s*<v>(.*?)</v>").ok()
}

/// The blocks of a marked-up fourth cell (`_RV_BLOCK_PATTERN.finditer`), and the text left over between and after them.
pub fn marked_blocks(text: &str) -> (Vec<MarkedBlock>, String) {
    let Some(re) = block_pattern() else { return (Vec::new(), text.to_string()) };
    let mut blocks = Vec::new();
    let mut rest = String::new();
    let mut at = 0;
    for m in re.captures_iter(text) {
        let (Some(whole), Some(r), Some(v)) = (m.get(0), m.get(1), m.get(2)) else { continue };
        rest.push_str(&text[at..whole.start()]);
        at = whole.end();
        blocks.push(MarkedBlock { reference: r.as_str().trim().to_string(), verse_markup: v.as_str().trim().to_string() });
    }
    rest.push_str(&text[at..]);
    (blocks, rest)
}

impl Row {
    pub fn column4(&self) -> Column4 {
        let Some(text) = self.cells.get(3) else { return Column4::Absent };
        if text.is_empty() {
            return Column4::Absent;
        }
        if text.trim().starts_with("<r>") {
            return Column4::Marked { blocks: marked_blocks(text).0 };
        }
        Column4::BoldList { phrases: text.split(',').map(|k| k.trim().to_string()).collect() }
    }

    /// [`Row::column4`], and with `per_line` (the STET flag `bold_terms_per_line`) a bold list written one term to a paragraph is read as written: see [`terms_per_line`].
    /// With `per_line` off this is exactly [`Row::column4`] (the Python parser's `text.split(",")`).
    pub fn column4_with(&self, per_line: bool) -> Column4 {
        match self.column4() {
            Column4::BoldList { phrases } if per_line => match self.cells.get(3).and_then(|t| terms_per_line(t)) {
                Some(terms) => Column4::BoldList { phrases: terms },
                None => Column4::BoldList { phrases },
            },
            other => other,
        }
    }

    /// True when the third cell is ignored for this row (the fourth is marked up).
    pub fn column3_ignored(&self) -> bool {
        self.cells.get(3).is_some_and(|t| t.trim().starts_with("<r>"))
    }
}

/// The bold terms of a fourth cell written **one term to a paragraph** (the cell text is its paragraphs joined by a newline), or `None` when the cell is not written that way and
/// the comma reading ([`Row::column4`]) applies. A cell is one-term-per-line when it has **two or more non-blank lines**, **no line ends with a comma**, and **no line has more than
/// one comma**; then each non-blank line, trimmed, is one term as written, a comma inside it included (`God, and Father`), blank lines are spacers, and the terms are ordered
/// **longest first** (a stable sort by length in characters, the file's order among equals) because the writer's first matching alternative wins at a position, so
/// `Father in heaven` has to be tried before its own first word `Father`.
///
/// What stays as it was, so that the bundled word lists read exactly as before: a cell of one non-blank line (a comma list in one paragraph, with or without a trailing empty
/// paragraph); a list wrapped over lines that end with a comma (`adorarle, adoraron,` / `adoración,`); a line with two or more commas is a comma list, not a phrase (`kubatiza` over
/// `wakibatizwa, atawabatiza, kubatizwa`, as the Swahili list has it).
pub fn terms_per_line(text: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = text.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() < 2 || lines.iter().any(|l| l.ends_with(',') || l.matches(',').count() > 1) {
        return None;
    }
    let mut terms: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    terms.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
    Some(terms)
}

struct Ctx<'a> {
    styles: Option<&'a Styles>,
    findings: Vec<Finding>,
    unknown_style_ids: BTreeMap<String, usize>,
    style_counts: BTreeMap<String, usize>,
    lost_wrappers: Vec<String>,
    lost: usize,
    odd_breaks: usize,
}

/// The most columns one cell is read as spanning. A Word table has at most 63 columns, so a `gridSpan` above this is not a span a table can have (a hostile file can write four
/// billion, and the cell's text would be repeated that many times): the cell is read as one column and a finding says so.
pub const MAX_GRID_SPAN: usize = 64;
/// The most rows a vertical merge is followed up through for the text of its cell. Rows continuing one merge are a few in a real table; a chain of hundreds is not followed to its top.
pub const MAX_VMERGE_ROWS: usize = 256;

fn tc_span(tc: Node<'_, '_>) -> usize {
    let n = tc_span_written(tc);
    if n > MAX_GRID_SPAN {
        1
    } else {
        n
    }
}

/// The `gridSpan` as the file writes it.
fn tc_span_written(tc: Node<'_, '_>) -> usize {
    tc.children()
        .find(|n| is_w(*n, "tcPr"))
        .and_then(|pr| pr.children().find(|n| is_w(*n, "gridSpan")))
        .and_then(|g| attr(g, "val"))
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or(1)
}

fn tc_vmerge_continue(tc: Node<'_, '_>) -> bool {
    tc.children()
        .find(|n| is_w(*n, "tcPr"))
        .and_then(|pr| pr.children().find(|n| is_w(*n, "vMerge")))
        .is_some_and(|m| matches!(attr(m, "val"), None | Some("continue")))
}

fn grid_before(tr: Node<'_, '_>) -> usize {
    tr.children()
        .find(|n| is_w(*n, "trPr"))
        .and_then(|pr| pr.children().find(|n| is_w(*n, "gridBefore")))
        .and_then(|g| attr(g, "val"))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
}

/// `tr.tc_at_grid_offset`.
fn tc_at<'a>(tr: Node<'a, 'a>, offset: usize) -> Option<Node<'a, 'a>> {
    let mut remaining = offset.checked_sub(grid_before(tr))?;
    for tc in tr.children().filter(|n| is_w(*n, "tc")) {
        if remaining == 0 {
            return Some(tc);
        }
        remaining = remaining.checked_sub(tc_span(tc))?;
    }
    None
}

/// The `w:tc` that holds a cell's content: a cell continuing a vertical merge is the one above it.
fn content_tc<'a>(mut tc: Node<'a, 'a>, mut tr: Node<'a, 'a>, offset: usize) -> Option<Node<'a, 'a>> {
    // a loop and not a recursion: a chain of a hundred thousand rows must not be a hundred thousand calls deep
    for _ in 0..=MAX_VMERGE_ROWS {
        if !tc_vmerge_continue(tc) {
            return Some(tc);
        }
        let above = tr.prev_siblings().skip(1).find(|n| is_w(*n, "tr"))?;
        tc = tc_at(above, offset)?;
        tr = above;
    }
    None
}

/// `row.cells`: `(content tc)` per layout-grid cell.
fn row_cells<'a>(tr: Node<'a, 'a>, findings: &mut Vec<Finding>, location: &str) -> Vec<Node<'a, 'a>> {
    let mut out = Vec::new();
    let mut offset = grid_before(tr);
    for tc in tr.children().filter(|n| is_w(*n, "tc")) {
        let span = tc_span(tc);
        if tc_span_written(tc) > MAX_GRID_SPAN {
            findings.push(Finding::new("merged_cells", Severity::Warning, format!("a cell spans more than {MAX_GRID_SPAN} columns, which a table cannot have; it is read as one column"), Some(location.to_string())));
        } else if span > 1 || tc_vmerge_continue(tc) || tc.children().find(|n| is_w(*n, "tcPr")).is_some_and(|pr| pr.children().any(|n| is_w(n, "vMerge"))) {
            findings.push(Finding::new("merged_cells", Severity::Warning, "a cell spans columns or rows; it is read the way python-docx reads it (the merged cell's text repeated at each grid position)", Some(location.to_string())));
        }
        match content_tc(tc, tr, offset) {
            Some(content) => {
                for _ in 0..span {
                    out.push(content);
                }
            }
            None => findings.push(Finding::new("merged_cell_unresolved", Severity::Warning, "a cell continues a vertical merge that has no cell above it (or one more than 256 rows high); it was left out", Some(location.to_string()))),
        }
        offset = offset.saturating_add(span);
    }
    out
}

/// `cell.text`, and the paragraph list of the cell (direct `w:p` children only).
fn cell_paragraphs<'a>(tc: Node<'a, 'a>, ctx: &mut Ctx<'_>, location: &str) -> Vec<Node<'a, 'a>> {
    let mut out = Vec::new();
    for child in tc.children().filter(Node::is_element) {
        if is_w(child, "p") {
            out.push(child);
        } else if is_w(child, "tbl") {
            ctx.findings.push(Finding::new("nested_table_not_read", Severity::Warning, format!("a table inside a cell is not read ({} characters of text)", all_text_len(child)), Some(location.to_string())));
        } else if is_w(child, "sdt") {
            ctx.findings.push(Finding::new("cell_content_control_not_read", Severity::Warning, format!("a content control inside a cell is not read ({} characters of text)", all_text_len(child)), Some(location.to_string())));
        }
    }
    out
}

fn read_para(p: Node<'_, '_>, ctx: &mut Ctx<'_>) -> String {
    ctx.lost += lost_text(p, &mut ctx.lost_wrappers);
    paragraph_text(p, &mut ctx.odd_breaks)
}

fn style_of(p: Node<'_, '_>, ctx: &mut Ctx<'_>, location: &str) -> Option<String> {
    let id = paragraph_style_id(p);
    let styles = ctx.styles?;
    let (found, id_missing) = styles.paragraph_style_name(id);
    if id_missing {
        *ctx.unknown_style_ids.entry(id.unwrap_or("").to_string()).or_insert(0) += 1;
    }
    match found {
        Some(name) => {
            if let Some(n) = &name {
                *ctx.style_counts.entry(n.clone()).or_insert(0) += 1;
            }
            name
        }
        None => {
            ctx.findings.push(Finding::new("no_default_paragraph_style", Severity::Warning, "the paragraph has no style and the document has no default paragraph style (python-docx fails here)", Some(location.to_string())));
            None
        }
    }
}

/// Read a STET word list.
pub fn read_stet(bytes: &[u8]) -> Result<Read<SourceTable>, ReadError> {
    let mut pkg = Package::open(bytes)?;
    let (main_path, xml) = pkg.main_document()?;
    let styles = pkg.styles(&main_path)?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| ReadError::Xml { part: main_path.clone(), message: e.to_string() })?;
    check_root(&main_path, &doc)?;
    let Some(body) = doc.root_element().children().find(|n| is_w(*n, "body")) else {
        return Ok(Read { value: SourceTable { tables: Vec::new() }, findings: vec![Finding::new("no_body", Severity::Warning, "the document has no body", None)] });
    };
    let mut ctx = Ctx { styles: styles.as_ref(), findings: Vec::new(), unknown_style_ids: BTreeMap::new(), style_counts: BTreeMap::new(), lost_wrappers: Vec::new(), lost: 0, odd_breaks: 0 };
    if let Some(s) = &styles {
        ctx.findings.extend(s.findings.iter().cloned());
    }
    if styles.is_none() {
        ctx.findings.push(Finding::new("no_styles_part", Severity::Warning, "the document has no styles part; paragraph style names are not known", None));
    }
    let mut tables = Vec::new();
    let mut stray_text = 0usize;
    let mut other: BTreeMap<String, usize> = BTreeMap::new();
    for child in body.children().filter(Node::is_element) {
        let name = child.tag_name().name();
        if child.tag_name().namespace() != Some(crate::xml::W) {
            *other.entry(format!("{{{}}}{name}", child.tag_name().namespace().unwrap_or(""))).or_insert(0) += 1;
            continue;
        }
        match name {
            "tbl" => {
                let t = tables.len() + 1;
                let mut rows = Vec::new();
                unread_children(child, &["tr", "tblPr", "tblGrid", "tblPrEx"], &format!("table {t}"), "row", &mut ctx.findings);
                for (ri, tr) in child.children().filter(|n| is_w(*n, "tr")).enumerate() {
                    let location = format!("table {t}, row {}", ri + 1);
                    unread_children(tr, &["tc", "trPr", "tblPrEx"], &location, "cell", &mut ctx.findings);
                    let cells_tc = row_cells(tr, &mut ctx.findings, &location);
                    let mut cells = Vec::new();
                    let mut cell_paras: Vec<Vec<Node<'_, '_>>> = Vec::new();
                    let mut last: Option<Node<'_, '_>> = None;
                    for tc in &cells_tc {
                        let paras = if last == Some(*tc) { cell_paragraphs_quiet(*tc) } else { cell_paragraphs(*tc, &mut ctx, &location) };
                        last = Some(*tc);
                        let texts: Vec<String> = paras.iter().map(|p| read_para(*p, &mut ctx)).collect();
                        cells.push(texts.join("\n"));
                        cell_paras.push(paras);
                    }
                    if cells.len() != 3 && cells.len() != 4 {
                        ctx.findings.push(Finding::new("row_cell_count", Severity::Warning, format!("the row has {} cells; a STET row has 3 (word, definition, verse list) or 4 (and the bold words or marked-up passages)", cells.len()), Some(location.clone())));
                    }
                    let mut definition = Vec::new();
                    if let Some(paras) = cell_paras.get(1) {
                        for p in paras {
                            let text = paragraph_text(*p, &mut 0);
                            let style = style_of(*p, &mut ctx, &location);
                            definition.push(Para { text, style });
                        }
                    }
                    let row = Row { cells, definition };
                    column4_findings(&row, &location, &mut ctx.findings);
                    rows.push(row);
                }
                tables.push(Table { rows });
            }
            "p" => {
                let text = paragraph_text(child, &mut 0);
                // text that matters has a letter or a digit (Unicode alphanumeric, any script): a lone backtick, quotes, dashes, spacing or zero-width characters do not
                if text.chars().any(char::is_alphanumeric) {
                    stray_text += 1;
                }
            }
            "sectPr" | "bookmarkStart" | "bookmarkEnd" | "proofErr" => {}
            other_name => *other.entry(other_name.to_string()).or_insert(0) += 1,
        }
    }
    match tables.len() {
        0 => ctx.findings.push(Finding::new("no_table", Severity::Warning, "the document has no table: there are no word entries in it", Some("body".into()))),
        1 => {}
        n => ctx.findings.push(Finding::new("several_tables", Severity::Warning, format!("the document has {n} tables; the rows of all of them are read, in order (python-docx's doc.tables)"), Some("body".into()))),
    }
    if stray_text > 0 {
        ctx.findings.push(Finding::new("body_text_outside_table", Severity::Warning, format!("{stray_text} paragraph(s) outside the table have text; they are not read"), Some("body".into())));
    }
    for (name, n) in other {
        ctx.findings.push(Finding::new("body_element_not_read", Severity::Warning, format!("{n} body-level `{name}` element(s) are not read"), Some("body".into())));
    }
    if ctx.lost > 0 {
        ctx.findings.push(Finding::new(
            "text_outside_runs",
            Severity::Warning,
            format!("{} piece(s) of text are inside {} and are not read (python-docx reads only the runs and hyperlinks that are direct children of a paragraph)", ctx.lost, ctx.lost_wrappers.join(", ")),
            None,
        ));
    }
    if ctx.odd_breaks > 0 {
        ctx.findings.push(Finding::new("unknown_break_type", Severity::Warning, format!("{} line break(s) have a type python-docx refuses; read as no text", ctx.odd_breaks), None));
    }
    for (id, n) in &ctx.unknown_style_ids {
        ctx.findings.push(Finding::new("style_id_not_found", Severity::Info, format!("{n} paragraph(s) name the style {id:?}, which the styles part does not define; the default paragraph style is used, as python-docx does"), None));
    }
    for (name, n) in &ctx.style_counts {
        if name != "Normal" && name != "List Paragraph" {
            ctx.findings.push(Finding::new("definition_style_read_as_plain", Severity::Info, format!("{n} definition paragraph(s) have the style {name:?}: only \"List Paragraph\" is a bullet, every other style is plain text"), None));
        }
    }
    let rows: usize = tables.iter().map(|t| t.rows.len()).sum();
    let (mut bold, mut marked, mut ignored3) = (0usize, 0usize, 0usize);
    for t in &tables {
        for r in &t.rows {
            match r.column4() {
                Column4::BoldList { .. } => bold += 1,
                Column4::Marked { .. } => {
                    marked += 1;
                    if r.cells.get(2).is_some_and(|c| !c.trim().is_empty()) {
                        ignored3 += 1;
                    }
                }
                Column4::Absent => {}
            }
        }
    }
    ctx.findings.push(Finding::new(
        "column4_shapes",
        Severity::Info,
        format!("{rows} row(s): {bold} with a bold-word list in the fourth cell, {marked} with marked-up passages ({ignored3} of them have a third cell that is ignored), {} without a fourth cell", rows - bold - marked),
        None,
    ));
    Ok(Read { value: SourceTable { tables }, findings: ctx.findings })
}

/// What sits where a table has rows or a row has cells and is neither (a content control `w:sdt`, `w:customXml`, a tracked change): python-docx does not read it, and the rows or cells inside
/// it are not in the word list. Said once per parent, with how many such elements and how much text is in them (`keep` are the children that belong there; bookmarks and the like carry no text).
fn unread_children(parent: Node<'_, '_>, keep: &[&str], location: &str, what: &str, findings: &mut Vec<Finding>) {
    const MARKS: [&str; 7] = ["bookmarkStart", "bookmarkEnd", "proofErr", "permStart", "permEnd", "commentRangeStart", "commentRangeEnd"];
    let (mut n, mut chars) = (0usize, 0usize);
    for c in parent.children().filter(Node::is_element) {
        let name = c.tag_name().name();
        let in_w = c.tag_name().namespace() == Some(crate::xml::W);
        if in_w && (keep.contains(&name) || MARKS.contains(&name)) {
            continue;
        }
        n += 1;
        chars += all_text_len(c);
    }
    if n > 0 {
        findings.push(Finding::new(
            "table_element_not_read",
            Severity::Warning,
            format!("{n} element(s) around the {what}s of the table (a content control or custom markup) are not read ({chars} characters of text), so the {what}s in them are not in the word list; in Word, remove the content control so they are plain table {what}s"),
            Some(location.to_string()),
        ));
    }
}

/// The paragraphs of a cell already counted (a cell repeated by a column span): no second round of findings.
fn cell_paragraphs_quiet<'a>(tc: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
    tc.children().filter(|n| is_w(*n, "p")).collect()
}

fn column4_findings(row: &Row, location: &str, findings: &mut Vec<Finding>) {
    let Some(text) = row.cells.get(3) else { return };
    if text.trim().starts_with("<r>") {
        let (blocks, rest) = marked_blocks(text);
        if blocks.is_empty() {
            findings.push(Finding::new("column4_marked_no_block", Severity::Warning, "the fourth cell starts with <r> but holds no <r>…</r><v>…</v> block; the row has no passages", Some(location.to_string())));
        } else if !rest.trim().is_empty() {
            findings.push(Finding::new("column4_unmatched_text", Severity::Warning, format!("text of the fourth cell outside any <r>…</r><v>…</v> block is dropped: {:?}", rest.trim().chars().take(60).collect::<String>()), Some(location.to_string())));
        }
    } else if text.contains("<r>") || text.contains("<v>") {
        findings.push(Finding::new("column4_mixed_shapes", Severity::Warning, "the fourth cell does not start with <r> but contains marked-up blocks: it is read as a comma list of words to bold (the two shapes are not both in one row)", Some(location.to_string())));
    }
}
