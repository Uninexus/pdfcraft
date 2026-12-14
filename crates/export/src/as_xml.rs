//! PDF layout mapping into a plain XML file: what each page says and how it is grouped.
//!
//! ```xml
//! <document title="…" xml:lang="en">
//!   <page number="1">
//!     <heading level="1">…</heading>
//!     <paragraph>… <strong>…</strong> <em>…</em></paragraph>
//!     <table><row><cell span="2">…</cell></row></table>
//!   </page>
//! </document>
//! ```
//!
//! Pictures, colours and positions are left out.

use super::layout::{Item, Page, items};
use craft_xml::{DECL, push_esc, push_esc_attr};

/// The document as XML: one `<page>` for each page, with its headings, paragraphs and tables in
/// reading order. `language` is named when it is a well formed tag.
pub fn xml(pages: &[Page], title: &str, language: Option<&str>) -> String {
    let mut o = String::from(DECL);
    o.push_str("<document title=\"");
    push_esc_attr(&mut o, title);
    if let Some(language) = super::language_tag(language) {
        o.push_str("\" xml:lang=\"");
        push_esc_attr(&mut o, language);
    }
    o.push_str("\">\n");
    let mut number = 1;
    if !pages.is_empty() {
        o.push_str("<page number=\"1\">\n");
    }
    for item in items(pages) {
        match item {
            Item::Para(runs, level) => {
                let mut body = String::new();
                for run in &runs {
                    // A heading's weight is what made it one.
                    let bold = run.block.bold && level == 0;
                    push_run(&mut body, &run.text, bold, run.block.italic);
                }
                if runs.iter().all(|r| r.text.chars().all(|c| c.is_whitespace() || !craft_xml::is_xml_char(c))) {
                    continue;
                }
                if level == 0 {
                    o.push_str(&format!("<paragraph>{body}</paragraph>\n"));
                } else {
                    o.push_str(&format!("<heading level=\"{level}\">{body}</heading>\n"));
                }
            }
            Item::Table(table) => {
                o.push_str("<table>\n");
                for row in &table.rows {
                    o.push_str("<row>");
                    for cell in row {
                        if cell.span > 1 {
                            o.push_str(&format!("<cell span=\"{}\">", cell.span));
                        } else {
                            o.push_str("<cell>");
                        }
                        push_run(&mut o, &cell.text, cell.bold, cell.italic);
                        o.push_str("</cell>");
                    }
                    o.push_str("</row>\n");
                }
                o.push_str("</table>\n");
            }
            Item::Img(_) => {}
            Item::PageBreak => {
                number += 1;
                o.push_str(&format!("</page>\n<page number=\"{number}\">\n"));
            }
        }
    }
    if !pages.is_empty() {
        o.push_str("</page>\n");
    }
    o.push_str("</document>\n");
    crate::links::resolve(o, |url| {
        let mut open = String::from("<link href=\"");
        push_esc_attr(&mut open, url);
        open.push_str("\">");
        (open, "</link>".to_string())
    })
}

fn push_run(o: &mut String, text: &str, bold: bool, italic: bool) {
    let styled = !text.trim().is_empty();
    let (bold, italic) = (bold && styled, italic && styled);
    if bold {
        o.push_str("<strong>");
    }
    if italic {
        o.push_str("<em>");
    }
    push_esc(o, text);
    if italic {
        o.push_str("</em>");
    }
    if bold {
        o.push_str("</strong>");
    }
}
