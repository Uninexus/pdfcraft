//! Comment and form data exchange (execution plan M5.6, M6.7). Layer L4.
//!
//! - **XFDF** (ISO 19444-1, Acrobat's "Export all to data file" / "Import comments", and form
//!   data): comments with their geometry, colours, flags, authors, dates, replies, pop-ups,
//!   ink, quadrilaterals, line ends, callouts, formatting (rich text, default style, border
//!   style and dashes, rotation, justification, fringe, line leaders) and a stamp's appearance;
//!   field values, nested by name.
//! - **FDF** (ISO 32000-2 §12.7.8): fields and comments in PDF syntax, with their appearances.
//! - Form data as **XML**, **CSV** and **tab-delimited text** (Acrobat's Export data formats), and
//!   Merge Data Files into a spreadsheet (`merge_csv`; `merge_csv_limited` caps the table at
//!   `MAX_MERGE_CELLS` cells).
//!
//! Import merges: a comment whose name (`/NM`) already exists on its page replaces it; field
//! values go through the form's own checks (formats, validation) and recalculate.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use pdfcraft_forms::{FieldKind, FieldValue};

mod appearance;
mod common;
mod fdf;
mod xfdf;

#[cfg(test)]
use common::{MAX_DEPTH, MAX_XML_DEPTH, arr, nums_of, parse_hex, text_of, xml_nesting_depth};
use common::{check_form_xml_depth, el_text, esc, parse_form_xml, xml_name};
use craft_xfdf::grammar::SUBTYPES;
pub use craft_xfdf::grammar::is_xfdf_comments;
use fdf::{ImportBudget, fdf_body, import_fdf, walk_fdf};
#[cfg(test)]
use fdf::{MAX_FDF_BYTES, MAX_FDF_OBJECTS};
pub use fdf::{export_fdf, export_fdf_comments};
#[cfg(test)]
use xfdf::{LOCKED, find_by_name};
pub use xfdf::{
    Outline, comment_count, comment_outlines, comment_pages, comment_rects, comments_bounds, export_xfdf, export_xfdf_comments, import_comments,
};
use xfdf::{apply_values, import_xfdf};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_format;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum DataError {
    #[error("this file isn't XFDF, FDF, XML or text form data")]
    UnknownFormat,
    #[error("the file can't be read: {0}")]
    Malformed(String),
    #[error("nothing in the file matches this document")]
    NothingImported,
    /// Every value the file gave for this document's fields was refused ([`Report::rejected`]):
    /// the names, as the caller wants them said.
    #[error("the form refused every value in the file, so nothing was imported: {0}")]
    Refused(String),
    #[error("FDF export exceeds the {0} limit; no data was exported")]
    ExportLimit(&'static str),
    #[error(transparent)]
    Cos(#[from] pdfcraft_cos::CosError),
}

/// What export writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Xfdf,
    Fdf,
    Xml,
    Csv,
    Txt,
    /// An XFA form's data as an XML Data Package (the engine writes it; for a form without
    /// XFA packets it is the XML format).
    Xdp,
}

impl Format {
    pub fn from_extension(ext: &str) -> Option<Format> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "xfdf" => Format::Xfdf,
            "fdf" => Format::Fdf,
            "xml" => Format::Xml,
            "xdp" => Format::Xdp,
            "csv" => Format::Csv,
            "txt" | "tab" | "tsv" => Format::Txt,
            _ => return None,
        })
    }
}

/// What import did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub comments: usize,
    pub fields: usize,
    /// Field values the form refused (format, validation, unknown options).
    pub rejected: Vec<String>,
    /// What the import left out of a comment it did import, each as "name: why" (an appearance
    /// it could not read: the comment is drawn from its other entries instead).
    pub skipped: Vec<String>,
    /// Names the file gives a value for that no field of the document has.
    pub unmatched: Vec<String>,
    /// Comments left out because the page they name is not in the document.
    pub off_page: usize,
    /// Rows of a CSV or tab-delimited table after the one imported (a form holds one row).
    pub extra_rows: usize,
    /// Comments whose action (/A or /AA) was not imported: an action can run code or open a file,
    /// so none is carried in. The comment itself is imported; each entry is its name.
    pub actions_dropped: Vec<String>,
}

/// The names of the fields that [`export_data`], [`export_xfdf`] and [`export_fdf`] leave out of
/// form data because their value was not read (`Field::value_omitted`: the form's values went over
/// the allowance), instead of writing them as empty or Off. Push buttons and signatures are not
/// form data and are never listed.
pub fn fields_left_out(doc: &Document) -> Vec<String> {
    pdfcraft_forms::fields(doc)
        .into_iter()
        .filter(|f| f.value_omitted && !matches!(f.kind, FieldKind::PushButton | FieldKind::Signature))
        .map(|f| f.name)
        .collect()
}

/// Form data as XML, CSV or tab-delimited text (Acrobat's Export data formats).
pub fn export_data(doc: &Document, format: Format) -> String {
    let fields: Vec<(String, String)> = pdfcraft_forms::fields(doc)
        .into_iter()
        // A field whose value was not read is left out rather than written as empty or Off.
        .filter(|f| !matches!(f.kind, FieldKind::PushButton | FieldKind::Signature) && !f.value_omitted)
        .map(|f| {
            let v = match f.kind {
                FieldKind::CheckBox | FieldKind::Radio if f.value.is_empty() => "Off".to_string(),
                _ => f.export_values().join(", "),
            };
            (f.name, v)
        })
        .collect();
    match format {
        Format::Xml | Format::Xdp => {
            let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<fields xmlns:xfdf=\"http://ns.adobe.com/xfdf-transition/\">\n");
            for (k, v) in &fields {
                let tag = xml_name(k);
                let orig = if tag == *k { String::new() } else { format!(" xfdf:original=\"{}\"", esc(k)) };
                let _ = writeln!(out, "<{tag}{orig}>{}</{tag}>", esc(v));
            }
            out.push_str("</fields>\n");
            out
        }
        Format::Csv => {
            // A formula-like cell gets a leading `'`, as in `merge_csv`; import takes it off again.
            let q = |s: &str| {
                let s = if csv_guarded(s) { format!("'{s}") } else { s.to_string() };
                if s.is_empty() || s.contains('\t') {
                    format!("\"{}\"", s.replace('"', "\"\""))
                } else {
                    let mut out = String::new();
                    craft_csv::push_field(&mut out, &s, ',');
                    out
                }
            };
            format!(
                "{}\n{}\n",
                fields.iter().map(|f| q(&f.0)).collect::<Vec<_>>().join(","),
                fields.iter().map(|f| q(&f.1)).collect::<Vec<_>>().join(",")
            )
        }
        _ => {
            // A formula-like cell gets a leading `'`, as in CSV; `tab_delimited` takes it off.
            let guard = |s: &str| if csv_guarded(s) { format!("'{s}") } else { s.to_string() };
            // Names stay on the one header line, their quotes literal.
            let name = |s: &str| guard(s).replace(['\t', '\n', '\r'], " ");
            // A value holding a tab or a line break, or starting with a quote, is quoted with its
            // quotes doubled, as spreadsheet programs write one, so it reads back unchanged.
            let value = |s: &str| {
                let s = guard(s);
                if s.contains(['\t', '\n', '\r']) || s.starts_with('"') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
            };
            format!(
                "{}\n{}\n",
                fields.iter().map(|f| name(&f.0)).collect::<Vec<_>>().join("\t"),
                fields.iter().map(|f| value(&f.1)).collect::<Vec<_>>().join("\t")
            )
        }
    }
}

/// The field values in a form data file (FDF or XFDF) or a filled-in PDF form, in file order.
pub fn data_values(bytes: &[u8]) -> Result<Vec<(String, Vec<String>)>, DataError> {
    if bytes.starts_with(b"%FDF") {
        let fdf = Document::open(std::sync::Arc::new(bytes.to_vec())).map_err(|e| DataError::Malformed(e.to_string()))?;
        let body = fdf_body(&fdf)?;
        let mut values = Vec::new();
        let mut budget = ImportBudget::new();
        if let Some(list) = body.get(b"Fields").map(|f| fdf.resolve(f)).and_then(|f| f.as_array().cloned()) {
            walk_fdf(&fdf, &list, "", &mut values, 0, &mut Vec::new(), &mut budget)?;
        }
        return Ok(values);
    }
    if bytes.starts_with(b"%PDF") || bytes.windows(5).take(1024).any(|w| w == b"%PDF-") {
        let doc = Document::open(std::sync::Arc::new(bytes.to_vec())).map_err(|e| DataError::Malformed(e.to_string()))?;
        return Ok(pdfcraft_forms::fields(&doc)
            .into_iter()
            .filter(|f| !matches!(f.kind, FieldKind::PushButton | FieldKind::Signature) && !f.value_omitted)
            .map(|f| {
                let v = if matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio) && f.value.is_empty() {
                    vec!["Off".to_string()]
                } else {
                    f.export_values()
                };
                (f.name, v)
            })
            .collect());
    }
    craft_xfdf::read_fields(bytes).map_err(|error| match error {
        craft_xfdf::Error::UnknownFormat => DataError::UnknownFormat,
        craft_xfdf::Error::Malformed(message) => DataError::Malformed(message),
    })
}

/// Merge Data Files into Spreadsheet: one CSV row per file, one column per field name (in the
/// order they first appear).
///
/// The names and values come from other people's files, and spreadsheet programs evaluate a cell
/// that starts with `=`, `+`, `-` or `@` (after any leading whitespace) as a formula. Such a cell
/// is written with a leading `'`, which keeps it text; a plain number such as `-12.5` is not.
pub fn merge_csv(files: &[Vec<(String, Vec<String>)>]) -> String {
    merge_csv_with_columns(files).0
}

/// Merge to CSV and report the number of distinct fields used to write the header. It has no size
/// cap: see [`merge_csv_limited`] for files that may be hostile.
pub fn merge_csv_with_columns(files: &[Vec<(String, Vec<String>)>]) -> (String, usize) {
    let columns = merge_columns(files);
    (merge_csv_table(&columns, files), columns.len())
}

/// The most cells (columns times rows, empty ones included) Merge Data Files writes. Every file
/// adds a row and every name no earlier file had adds a column, so files that each bring their
/// own names make a table that grows with the square of their number; the cap stops that from
/// filling memory and the disk (a million cells is a few megabytes of commas).
pub const MAX_MERGE_CELLS: usize = 2_000_000;

/// [`merge_csv`] for files that may be hostile: the CSV and its column count (a header cell can
/// hold commas or line breaks, so the count is not found by splitting the header), or an error
/// when the table would hold more than [`MAX_MERGE_CELLS`] cells.
pub fn merge_csv_limited(files: &[Vec<(String, Vec<String>)>]) -> Result<(String, usize), String> {
    let columns = merge_columns(files);
    let cells = columns.len().saturating_mul(files.len());
    if cells > MAX_MERGE_CELLS {
        return Err(format!(
            "the files would make a table of {} columns and {} rows; at most {MAX_MERGE_CELLS} cells are written, so merge fewer files or files that share their field names",
            columns.len(),
            files.len()
        ));
    }
    Ok((merge_csv_table(&columns, files), columns.len()))
}

/// The distinct field names of `files`, in the order they first appear.
fn merge_columns(files: &[Vec<(String, Vec<String>)>]) -> Vec<&str> {
    let mut columns: Vec<&str> = Vec::new();
    let mut known: HashSet<&str> = HashSet::new();
    for f in files {
        for (k, _) in f {
            if known.insert(k.as_str()) {
                columns.push(k);
            }
        }
    }
    columns
}

fn merge_csv_table(columns: &[&str], files: &[Vec<(String, Vec<String>)>]) -> String {
    let literal = |s: &str| if runs_as_formula(s) { format!("'{s}") } else { s.to_string() };
    let q = |s: &str| {
        let s = literal(s);
        if s.contains('\t') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            let mut out = String::new();
            craft_csv::push_field(&mut out, &s, ',');
            out
        }
    };
    let mut out = columns.iter().map(|c| q(c)).collect::<Vec<_>>().join(",");
    out.push('\n');
    for f in files {
        // The first value of a name repeated in one file wins, as the scan it replaces found it.
        let mut by_name: HashMap<&str, &Vec<String>> = HashMap::new();
        for (k, v) in f {
            by_name.entry(k.as_str()).or_insert(v);
        }
        let row: Vec<String> = columns.iter().map(|c| by_name.get(c).map_or(String::new(), |v| q(&v.join(", ")))).collect();
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

/// Whether a spreadsheet program runs CSV cell `s` as a formula: after any leading whitespace it
/// starts with `=` or `@`, or with `+` or `-` and is not a plain number.
fn runs_as_formula(s: &str) -> bool {
    let t = s.trim_start();
    match t.chars().next() {
        Some('=' | '@') => true,
        Some('+' | '-') => !t.parse::<f64>().is_ok_and(f64::is_finite),
        _ => false,
    }
}

/// Whether Export Data writes CSV cell `s` with a leading `'`: it runs as a formula, or it already
/// starts with `'` in front of one. That second case gets one more `'`, so [`csv_text`] can take
/// exactly one off on import and every value comes back unchanged.
fn csv_guarded(s: &str) -> bool {
    runs_as_formula(s.trim_start_matches('\''))
}

/// A CSV cell's text without the `'` that Export Data added (see [`csv_guarded`]).
fn csv_text(cell: String) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if csv_guarded(rest) => rest.to_string(),
        _ => cell,
    }
}

// Inspect the first logical record: tabs within quoted CSV cells are data. A quote
// in the middle of an unquoted TSV name stays literal, as in the TSV reader.
fn has_tab_delimiter(text: &str) -> bool {
    let mut quoted = false;
    let mut cell_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
            }
            '"' if quoted || cell_start => {
                quoted = !quoted;
                cell_start = false;
            }
            '\t' if !quoted => return true,
            '\r' | '\n' if !quoted => return false,
            ',' if !quoted => cell_start = true,
            _ => cell_start = false,
        }
    }
    // An unclosed quote can be a literal TSV field-name character.
    quoted && text.lines().next().is_some_and(|line| line.contains('\t'))
}

/// Form data from XML, CSV or tab-delimited text.
fn import_table(doc: &mut Document, text: &str) -> Result<Report, DataError> {
    let mut report = Report::default();
    let t = text.trim_start_matches('\u{feff}');
    let values: Vec<(String, Vec<String>)> = if t.trim_start().starts_with('<') {
        check_form_xml_depth(t)?;
        let root = parse_form_xml(t).map_err(|e| DataError::Malformed(e.to_string()))?;
        root.elements()
            .map(|c| {
                let name = c.attr_local("original").map(str::to_owned).unwrap_or_else(|| c.local().to_string());
                // Comments and processing instructions do not end a field's character data.
                (name, vec![el_text(c)])
            })
            .collect()
    } else if has_tab_delimiter(t) {
        let (values, extra) = tab_delimited(t)?;
        report.extra_rows = extra;
        values
    } else {
        // CSV with quotes: a quoted value may hold commas, doubled quotes and line breaks.
        let mut records: Vec<(Vec<String>, bool)> = Vec::new();
        let mut record = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        let mut has_quotes = false;
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    cur.push('"');
                    chars.next();
                }
                '"' => {
                    quoted = !quoted;
                    has_quotes = true;
                }
                ',' if !quoted => record.push(std::mem::take(&mut cur)),
                '\r' if !quoted && chars.peek() == Some(&'\n') => {}
                '\n' if !quoted => {
                    record.push(std::mem::take(&mut cur));
                    records.push((std::mem::take(&mut record), std::mem::take(&mut has_quotes)));
                }
                c => cur.push(c),
            }
        }
        record.push(cur);
        records.push((record, has_quotes));
        // Blank lines (such as the one a trailing line break leaves) are not records, but a
        // quoted empty value is a record that clears a field.
        let mut records =
            records.into_iter().filter(|(r, has_quotes)| *has_quotes || !matches!(r.as_slice(), [only] if only.is_empty())).map(|(r, _)| r);
        let (Some(head), Some(row)) = (records.next(), records.next()) else { return Err(DataError::UnknownFormat) };
        // Text exported from a one-field form has no tab to show for it (#1321). CSV quotes a
        // value with a comma, so one name over several unquoted cells is that text, not CSV.
        if head.len() == 1 && row.len() > 1 {
            let (values, extra) = tab_delimited(t)?;
            report.extra_rows = extra;
            values
        } else {
            // Rows of empty cells, as spreadsheets leave behind, hold nothing to lose.
            report.extra_rows = records.filter(|r| r.iter().any(|c| !c.is_empty())).count();
            head.into_iter().zip(row).map(|(k, v)| (csv_text(k), vec![csv_text(v)])).collect()
        }
    };
    apply_values(doc, &values, &mut report);
    Ok(report)
}

/// The names and values of one row of a table.
type Row = Vec<(String, Vec<String>)>;

/// Tab-delimited text: a line of names and a row of values, with how many more rows hold anything.
fn tab_delimited(t: &str) -> Result<(Row, usize), DataError> {
    let Some((head, body)) = t.split_once('\n') else { return Err(DataError::UnknownFormat) };
    let mut rows = tab_rows(body).into_iter();
    let Some(row) = rows.next() else { return Err(DataError::UnknownFormat) };
    let head = head.strip_suffix('\r').unwrap_or(head);
    let values = head.split('\t').map(|k| csv_text(k.to_string())).zip(row).map(|(k, v)| (k, vec![csv_text(v)])).collect();
    Ok((values, rows.filter(|r| r.iter().any(|c| !c.is_empty())).count()))
}

/// The rows and cells of tab-delimited values. A quoted cell ([`quoted_cell`]) may hold tabs and
/// line breaks; any other quote is part of the text.
fn tab_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut rest = text;
    while !rest.is_empty() || !row.is_empty() {
        let (cell, after) = quoted_cell(rest).unwrap_or_else(|| {
            let (cell, after) = rest.split_at(rest.find(['\t', '\n']).unwrap_or(rest.len()));
            let cell = if after.starts_with('\n') { cell.strip_suffix('\r').unwrap_or(cell) } else { cell };
            (cell.to_string(), after)
        });
        row.push(cell);
        if let Some(next) = after.strip_prefix('\t') {
            rest = next;
            // A tab at the very end of the text leaves one more, empty, cell.
            if rest.is_empty() {
                row.push(String::new());
                rows.push(std::mem::take(&mut row));
            }
        } else {
            rest = after.strip_prefix("\r\n").or_else(|| after.strip_prefix('\n')).unwrap_or(after);
            rows.push(std::mem::take(&mut row));
        }
    }
    rows
}

/// The quoted cell `text` starts with, its doubled quotes made single, and what follows it.
/// `None` when the closing quote is missing or does not end the cell.
fn quoted_cell(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('"')?;
    let mut cell = String::new();
    loop {
        let (part, after) = rest.split_once('"')?;
        cell.push_str(part);
        match after.strip_prefix('"') {
            Some(more) => {
                cell.push('"');
                rest = more;
            }
            None => {
                let ends = after.is_empty() || after.starts_with(['\t', '\n']) || after.starts_with("\r\n");
                return ends.then_some((cell, after));
            }
        }
    }
}

/// Import comments and/or field values from XFDF, FDF, XML, CSV or tab-delimited text
/// (detected from the content). All or nothing: on an error `doc` is left as it was.
pub fn import(doc: &mut Document, bytes: &[u8]) -> Result<Report, DataError> {
    let mut work = doc.clone();
    let report = import_into(&mut work, bytes)?;
    *doc = work;
    Ok(report)
}

fn import_into(doc: &mut Document, bytes: &[u8]) -> Result<Report, DataError> {
    let report = if bytes.starts_with(b"%FDF") {
        import_fdf(doc, bytes)?
    } else {
        let text = String::from_utf8_lossy(bytes);
        let t = text.trim_start_matches('\u{feff}').trim_start();
        if t.starts_with("<?xml") || t.starts_with("<xfdf") || t.starts_with('<') {
            match import_xfdf(doc, t) {
                Err(DataError::UnknownFormat) => import_table(doc, t)?,
                other => other?,
            }
        } else {
            import_table(doc, &text)?
        }
    };
    if report.comments == 0 && report.fields == 0 && report.rejected.is_empty() {
        return Err(DataError::NothingImported);
    }
    Ok(report)
}
