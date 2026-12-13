//! A PDF from Markdown: `craft_markdown` reads the text (a CommonMark subset with tables and
//! strikethrough) and this module lays its blocks out on pages: headings (which also become
//! bookmarks), paragraphs with bold, italic, code and links, nested lists, quotes, code blocks,
//! rules and tables.
//!
//! The text is set in the standard Helvetica and Courier faces. A document with a letter they
//! can't draw is set whole in the bundled Inter face, which has no bold, italic or fixed width
//! here; a letter Inter lacks too is refused. Pictures are never read from disk or the network:
//! each one's description stands where it was, after "Picture not included". Web and mail links can be followed; other links are plain text.

use craft_flow::{FBlock, FTable, Fmt, Inline, Kind, Para};
use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use pdfcraft_fonts::Std14;

use crate::text_font::{self, TextFont};
use crate::{CreateError, Pages, set_title};

/// The largest Markdown text laid out.
pub const MAX_MARKDOWN_BYTES: usize = 4 * 1024 * 1024;
/// The most pages one Markdown file makes.
const MAX_PAGES: usize = 5000;
/// The most headings listed as bookmarks.
const MAX_BOOKMARKS: usize = 5000;
/// The narrowest a table column gets; a table with more columns than fit is written row by row.
const MIN_COLUMN: f64 = 36.0;

const MARGIN: f64 = 72.0;
const BODY: f64 = 11.0;
const CODE: f64 = 9.5;
const LINE: f64 = 1.3;
/// How far a list level or a quote moves in.
const INDENT: f64 = 18.0;
const CELL_PAD: f64 = 4.0;
const LINK_BLUE: &str = "0 0.27 0.68";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Regular,
    Bold,
    Italic,
    BoldItalic,
    Code,
}

const FACES: [(Face, Std14, &str); 5] = [
    (Face::Regular, Std14::Helvetica, "F1"),
    (Face::Bold, Std14::HelveticaBold, "F2"),
    (Face::Italic, Std14::HelveticaOblique, "F3"),
    (Face::BoldItalic, Std14::HelveticaBoldOblique, "F4"),
    (Face::Code, Std14::Courier, "F5"),
];

/// Text in one style.
#[derive(Clone)]
struct Span {
    text: String,
    face: Face,
    strike: bool,
    link: Option<std::sync::Arc<str>>,
}

/// A piece of a laid-out line.
struct Piece {
    span: Span,
    x: f64,
    width: f64,
}

/// The fonts of the document: the five standard faces, or Inter for every one of them.
struct Fonts {
    standard: Vec<(Face, TextFont)>,
    inter: Option<TextFont>,
}

impl Fonts {
    fn get(&self, face: Face) -> Option<&TextFont> {
        self.inter.as_ref().or_else(|| self.standard.iter().find(|(f, _)| *f == face).map(|(_, font)| font))
    }

    fn name(&self, face: Face) -> &'static str {
        if self.inter.is_some() {
            return "F1";
        }
        FACES.iter().find(|(f, ..)| *f == face).map_or("F1", |(.., name)| name)
    }

    fn width(&self, text: &str, face: Face, size: f64) -> f64 {
        self.get(face).map_or(0.0, |font| font.width(text, size))
    }

    fn resources(&self) -> Dict {
        let mut fonts = Dict::new();
        match &self.inter {
            Some(font) => fonts.set(b"F1".to_vec(), Object::Ref(font.font())),
            None => {
                for (face, font) in &self.standard {
                    fonts.set(self.name(*face).as_bytes().to_vec(), Object::Ref(font.font()));
                }
            }
        }
        let mut resources = Dict::new();
        resources.set(b"Font".to_vec(), Object::Dict(fonts));
        resources
    }
}

#[derive(Default)]
struct Sheet {
    content: Vec<u8>,
    links: Vec<([f64; 4], std::sync::Arc<str>)>,
}

/// A heading for the bookmarks: its level, title, page and height on it.
struct Heading {
    level: u8,
    title: String,
    page: usize,
    top: f64,
}

struct Layout {
    fonts: Fonts,
    size: (f64, f64),
    sheets: Vec<Sheet>,
    /// The next line's top, from the page's bottom.
    y: f64,
    headings: Vec<Heading>,
}

impl Layout {
    fn width(&self) -> f64 {
        (self.size.0 - 2.0 * MARGIN).max(72.0)
    }

    fn top(&self) -> f64 {
        self.size.1 - MARGIN
    }

    fn at_top(&self) -> bool {
        self.y >= self.top() - 0.01
    }

    fn new_page(&mut self) -> Result<(), CreateError> {
        if self.sheets.len() >= MAX_PAGES {
            return Err(CreateError::Invalid(format!("the Markdown file needs more than {MAX_PAGES} pages")));
        }
        self.sheets.push(Sheet::default());
        self.y = self.top();
        Ok(())
    }

    /// Starts a new page unless `height` still fits on this one.
    fn room(&mut self, height: f64) -> Result<(), CreateError> {
        if self.y - height < MARGIN && !self.at_top() {
            self.new_page()?;
        }
        Ok(())
    }

    /// Space between blocks, none at the top of a page.
    fn gap(&mut self, height: f64) {
        if !self.at_top() {
            self.y -= height;
        }
    }

    fn draw(&mut self, ops: &str) {
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.content.extend_from_slice(ops.as_bytes());
            sheet.content.push(b'\n');
        }
    }

    /// Writes one line's pieces with their baseline at `baseline`, starting at `left`.
    fn line(&mut self, pieces: &[Piece], left: f64, baseline: f64, size: f64) -> Result<(), CreateError> {
        for piece in pieces {
            let x = left + piece.x;
            let shown = self.fonts.get(piece.span.face).ok_or_else(|| CreateError::Invalid("a font is missing".into()))?.show(&piece.span.text)?;
            let name = self.fonts.name(piece.span.face);
            let colour = if piece.span.link.is_some() { LINK_BLUE } else { "0 0 0" };
            let Some(sheet) = self.sheets.last_mut() else { return Ok(()) };
            sheet.content.extend_from_slice(format!("BT {colour} rg /{name} {size} Tf {x:.2} {baseline:.2} Td ").as_bytes());
            sheet.content.extend_from_slice(&shown);
            sheet.content.extend_from_slice(b" Tj ET\n");
            if piece.span.strike {
                let middle = baseline + size * 0.3;
                sheet
                    .content
                    .extend_from_slice(format!("{colour} RG 0.6 w {x:.2} {middle:.2} m {:.2} {middle:.2} l S\n", x + piece.width).as_bytes());
            }
            if let Some(link) = &piece.span.link {
                sheet.links.push(([x, baseline - size * 0.25, x + piece.width, baseline + size * 0.85], link.clone()));
            }
        }
        Ok(())
    }

    /// Breaks `spans` into lines no wider than `width`, at spaces and `\n`; a word wider than a
    /// line is broken between characters.
    fn wrap(&self, spans: &[Span], size: f64, width: f64) -> Vec<Vec<Piece>> {
        let mut lines = Vec::new();
        let mut line: Vec<Piece> = Vec::new();
        let mut x = 0.0;
        // The space waiting to be written before the next word on the same line.
        let mut space: Option<Span> = None;
        // Words may change style in the middle ("**bo**ld"): they are placed whole.
        let mut word: Vec<Span> = Vec::new();
        let place = |word: &mut Vec<Span>, space: &mut Option<Span>, line: &mut Vec<Piece>, x: &mut f64, lines: &mut Vec<Vec<Piece>>| {
            if word.is_empty() {
                return;
            }
            let length: f64 = word.iter().map(|s| self.fonts.width(&s.text, s.face, size)).sum();
            let gap = space.as_ref().map_or(0.0, |s| self.fonts.width(" ", s.face, size));
            if !line.is_empty() && *x + gap + length > width {
                lines.push(std::mem::take(line));
                *x = 0.0;
                *space = None;
            }
            if let Some(span) = space.take().filter(|_| !line.is_empty()) {
                let w = self.fonts.width(" ", span.face, size);
                append(line, span, *x, w);
                *x += w;
            }
            for span in word.drain(..) {
                let w = self.fonts.width(&span.text, span.face, size);
                if *x + w <= width {
                    append(line, span, *x, w);
                    *x += w;
                    continue;
                }
                // Too long for any line: character by character, each measured once.
                let mut run = Span { text: String::new(), ..span.clone() };
                let mut run_width = 0.0;
                for c in span.text.chars() {
                    let w = self.fonts.width(c.encode_utf8(&mut [0; 4]), span.face, size);
                    if *x + run_width + w > width && (*x > 0.0 || run_width > 0.0) {
                        if !run.text.is_empty() {
                            append(line, run.clone(), *x, run_width);
                        }
                        lines.push(std::mem::take(line));
                        (*x, run_width) = (0.0, 0.0);
                        run.text.clear();
                    }
                    run.text.push(c);
                    run_width += w;
                }
                if !run.text.is_empty() {
                    append(line, run, *x, run_width);
                    *x += run_width;
                }
            }
        };
        for span in spans {
            let mut rest = span.text.as_str();
            while !rest.is_empty() {
                let end = rest.find([' ', '\t', '\n']).unwrap_or(rest.len());
                if end > 0 {
                    word.push(Span { text: rest.get(..end).unwrap_or_default().to_string(), ..span.clone() });
                    rest = rest.get(end..).unwrap_or_default();
                    continue;
                }
                place(&mut word, &mut space, &mut line, &mut x, &mut lines);
                if rest.starts_with('\n') {
                    lines.push(std::mem::take(&mut line));
                    x = 0.0;
                    space = None;
                } else {
                    space = Some(Span { text: " ".to_string(), ..span.clone() });
                }
                rest = rest.get(1..).unwrap_or_default();
            }
        }
        place(&mut word, &mut space, &mut line, &mut x, &mut lines);
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// A heading, paragraph, list item, quoted line or rule.
    fn paragraph(&mut self, para: &Para, number: Option<u32>) -> Result<(), CreateError> {
        if para.kind == Kind::Rule {
            self.gap(6.0);
            self.room(8.0)?;
            let (y, right) = (self.y - 4.0, MARGIN + self.width());
            self.draw(&format!("0.6 0.6 0.6 RG 0.8 w {MARGIN} {y:.2} m {right:.2} {y:.2} l S"));
            self.y -= 14.0;
            return Ok(());
        }
        let (size, bold, level) = match para.kind {
            Kind::Heading(level) => {
                let size = match level {
                    1 => 22.0,
                    2 => 17.0,
                    3 => 14.0,
                    4 => 12.0,
                    _ => BODY,
                };
                (size, true, Some(level))
            }
            Kind::Title => (22.0, true, Some(1)),
            _ => (BODY, false, None),
        };
        let spans = spans(&para.inlines, bold);
        let quote = if para.kind == Kind::Quote { INDENT } else { 0.0 };
        let list = para.list.map_or(0.0, |l| INDENT * (f64::from(l.level.min(8)) + 1.0));
        let left = MARGIN + (quote + list).min(self.width() - 72.0).max(0.0);
        let lines = self.wrap(&spans, size, MARGIN + self.width() - left);
        let step = size * LINE;
        if level.is_some() {
            self.gap(size * 0.6);
            // A heading stays with at least two lines of what follows it.
            self.room(step * lines.len().max(1) as f64 + 2.0 * BODY * LINE)?;
        } else {
            self.gap(if para.list.is_some() || para.kind == Kind::Quote { 2.0 } else { 6.0 });
        }
        for (i, pieces) in lines.iter().enumerate() {
            self.room(step)?;
            if i == 0 {
                if let Some(level) = level
                    && self.headings.len() < MAX_BOOKMARKS
                {
                    let title: String = spans.iter().map(|s| s.text.as_str()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                    if !title.is_empty() {
                        self.headings.push(Heading { level, title, page: self.sheets.len().saturating_sub(1), top: self.y });
                    }
                }
                if let Some(info) = para.list {
                    let marker = match (info.ordered, number) {
                        (true, Some(n)) => format!("{n}."),
                        _ => "\u{2022}".to_string(),
                    };
                    let marker = Span { text: marker, face: Face::Regular, strike: false, link: None };
                    let width = self.fonts.width(&marker.text, marker.face, size);
                    let piece = Piece { span: marker, x: 0.0, width };
                    self.line(&[piece], left - width - 5.0, self.y - size, size)?;
                }
            }
            if para.kind == Kind::Quote {
                let (x, bottom) = (left - 10.0, self.y - step);
                self.draw(&format!("0.75 0.75 0.75 rg {x:.2} {bottom:.2} 2.5 {step:.2} re f"));
            }
            self.line(pieces, left, self.y - size, size)?;
            self.y -= step;
        }
        if level.is_some() {
            self.y -= 2.0;
        }
        Ok(())
    }

    /// One line of a code block: fixed width on a grey band, broken where it is too long.
    fn code(&mut self, para: &Para, level: u8) -> Result<(), CreateError> {
        let text: String = spans(&para.inlines, false).iter().map(|s| s.text.as_str()).collect();
        let left = MARGIN + (INDENT * f64::from(level)).min(self.width() - 72.0);
        let width = MARGIN + self.width() - left;
        let room = width - 2.0 * CELL_PAD;
        let step = CODE * LINE;
        let mut rows = vec![String::new()];
        let mut used = 0.0;
        for c in text.chars().flat_map(|c| if c == '\t' { "    ".chars().collect::<Vec<_>>() } else { vec![c] }) {
            let w = self.fonts.width(c.encode_utf8(&mut [0; 4]), Face::Code, CODE);
            if used + w > room && used > 0.0 {
                rows.push(String::new());
                used = 0.0;
            }
            if let Some(row) = rows.last_mut() {
                row.push(c);
            }
            used += w;
        }
        for row in rows {
            self.room(step)?;
            let bottom = self.y - step;
            self.draw(&format!("0.94 0.94 0.94 rg {left:.2} {bottom:.2} {width:.2} {step:.2} re f"));
            if !row.is_empty() {
                let span = Span { text: row, face: Face::Code, strike: false, link: None };
                let width = self.fonts.width(&span.text, Face::Code, CODE);
                self.line(&[Piece { span, x: 0.0, width }], left + CELL_PAD, self.y - CODE, CODE)?;
            }
            self.y -= step;
        }
        Ok(())
    }

    /// Each column as wide as its longest cell wants. When that is too wide, every column keeps
    /// room for its longest word if they all can, and the rest is shared by what is wanted.
    fn column_widths(&self, cells: &[Vec<(Vec<Span>, bool)>], columns: usize) -> Vec<f64> {
        let mut wanted = vec![MIN_COLUMN; columns];
        let mut least = vec![MIN_COLUMN; columns];
        for row in cells {
            for ((spans, _), (want, least)) in row.iter().zip(wanted.iter_mut().zip(least.iter_mut())) {
                let mut length = 0.0;
                for span in spans {
                    length += self.fonts.width(&span.text, span.face, BODY);
                    for word in span.text.split([' ', '\n', '\t']) {
                        *least = least.max(self.fonts.width(word, span.face, BODY) + 2.0 * CELL_PAD + 1.0);
                    }
                }
                *want = want.max(length + 2.0 * CELL_PAD + 1.0);
            }
        }
        let total: f64 = wanted.iter().sum();
        if total <= self.width() {
            return wanted;
        }
        if least.iter().sum::<f64>() > self.width() {
            least = vec![MIN_COLUMN; columns];
        }
        let floor: f64 = least.iter().sum();
        let share = (self.width() - floor).max(0.0) / (total - floor).max(1.0);
        wanted.iter().zip(&least).map(|(want, least)| least + (want - least).max(0.0) * share).collect()
    }

    fn table(&mut self, table: &FTable) -> Result<(), CreateError> {
        let columns = table.cols();
        if columns == 0 {
            return Ok(());
        }
        let cells: Vec<Vec<(Vec<Span>, bool)>> = table
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        let mut all = Vec::new();
                        for block in &cell.blocks {
                            if let FBlock::Para(p) = block {
                                if !all.is_empty() {
                                    all.push(Span { text: "\n".into(), face: Face::Regular, strike: false, link: None });
                                }
                                all.extend(spans(&p.inlines, cell.header));
                            }
                        }
                        (all, cell.header)
                    })
                    .collect()
            })
            .collect();
        self.gap(8.0);
        // More columns than can be told apart: each row on its own line.
        if columns as f64 * MIN_COLUMN > self.width() {
            for row in cells {
                let mut para = Para::default();
                let text = row.iter().map(|(spans, _)| spans.iter().map(|s| s.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" | ");
                para.push_text(&text, &Fmt::default());
                self.paragraph(&para, None)?;
            }
            return Ok(());
        }
        let widths = self.column_widths(&cells, columns);
        let step = BODY * LINE;
        for (r, row) in cells.iter().enumerate() {
            let lines: Vec<Vec<Vec<Piece>>> = widths
                .iter()
                .enumerate()
                .map(|(c, w)| row.get(c).map_or_else(Vec::new, |(spans, _)| self.wrap(spans, BODY, w - 2.0 * CELL_PAD)))
                .collect();
            let tall = lines.iter().map(Vec::len).max().unwrap_or(0).max(1);
            let header = r == 0 && row.iter().any(|(_, header)| *header);
            // A row moves to the next page whole when it fits on one.
            let height = step * tall as f64 + 2.0 * CELL_PAD;
            if height <= self.top() - MARGIN {
                self.room(height)?;
            }
            let mut done = 0;
            while done < tall {
                self.room(step + 2.0 * CELL_PAD)?;
                let fit = (((self.y - MARGIN - 2.0 * CELL_PAD) / step).floor().max(1.0) as usize).min(tall - done);
                let height = step * fit as f64 + 2.0 * CELL_PAD;
                let bottom = self.y - height;
                let mut x = MARGIN;
                for (w, cell) in widths.iter().zip(&lines) {
                    if header {
                        self.draw(&format!("0.92 0.92 0.92 rg {x:.2} {bottom:.2} {w:.2} {height:.2} re f"));
                    }
                    self.draw(&format!("0.6 0.6 0.6 RG 0.5 w {x:.2} {bottom:.2} {w:.2} {height:.2} re S"));
                    for (i, pieces) in cell.iter().skip(done).take(fit).enumerate() {
                        self.line(pieces, x + CELL_PAD, self.y - CELL_PAD - BODY - step * i as f64, BODY)?;
                    }
                    x += w;
                }
                self.y = bottom;
                done += fit;
                if done < tall {
                    self.new_page()?;
                }
            }
        }
        Ok(())
    }

    fn blocks(&mut self, blocks: &[FBlock]) -> Result<(), CreateError> {
        // The next number of the ordered list at each level.
        let mut numbers: Vec<Option<u32>> = vec![None; 9];
        let mut in_code = false;
        for block in blocks {
            match block {
                FBlock::Para(p) if p.kind == Kind::Code => {
                    if !in_code {
                        self.gap(6.0);
                        in_code = true;
                    }
                    self.code(p, p.list.map_or(0, |l| l.level.min(8).saturating_add(1)))?;
                }
                FBlock::Para(p) => {
                    in_code = false;
                    let number = match p.list {
                        Some(info) => {
                            let level = usize::from(info.level.min(8));
                            for deeper in numbers.iter_mut().skip(level + 1) {
                                *deeper = None;
                            }
                            let slot = numbers.get_mut(level);
                            if info.ordered {
                                slot.map(|slot| {
                                    let n = slot.unwrap_or(info.start);
                                    *slot = Some(n.saturating_add(1));
                                    n
                                })
                            } else {
                                if let Some(slot) = slot {
                                    *slot = None;
                                }
                                None
                            }
                        }
                        None => {
                            numbers.fill(None);
                            None
                        }
                    };
                    self.paragraph(p, number)?;
                }
                FBlock::Table(table) => {
                    in_code = false;
                    numbers.fill(None);
                    self.table(table)?;
                }
            }
        }
        Ok(())
    }
}

/// Adds a piece to a line, joining it to the piece before when they look the same.
fn append(line: &mut Vec<Piece>, span: Span, x: f64, width: f64) {
    if let Some(last) = line.last_mut()
        && last.span.face == span.face
        && last.span.strike == span.strike
        && last.span.link == span.link
    {
        last.span.text.push_str(&span.text);
        last.width += width;
        return;
    }
    line.push(Piece { span, x, width });
}

/// The styled text of a block's content; a picture is named where it stood.
fn spans(inlines: &[Inline], bold: bool) -> Vec<Span> {
    let span = |text: String, fmt: &Fmt| {
        let face = match (fmt.code, bold || fmt.bold, fmt.italic) {
            (true, ..) => Face::Code,
            (false, true, true) => Face::BoldItalic,
            (false, true, false) => Face::Bold,
            (false, false, true) => Face::Italic,
            (false, false, false) => Face::Regular,
        };
        let followed = |link: &&std::sync::Arc<str>| {
            let lower = link.to_ascii_lowercase();
            ["http://", "https://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
        };
        Span { text, face, strike: fmt.strike, link: fmt.link.as_ref().filter(followed).cloned() }
    };
    inlines
        .iter()
        .filter_map(|inline| match inline {
            Inline::Text(text, fmt) => Some(span(text.replace('\r', ""), fmt)),
            // A picture carried inside the file: named as the others are.
            Inline::Image(image) => Some(span(image.alt.clone(), &Fmt { italic: true, ..Fmt::default() })),
            _ => None,
        })
        .collect()
}

/// `text` with "Picture not included" put in front of each picture's description, outside code.
/// The parser keeps only the description of a picture it can't carry, which would read as the
/// author's own words.
fn mark_pictures(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<char> = None;
    for line in text.split_inclusive('\n') {
        let start = line.trim_start();
        let mark = ['`', '~'].into_iter().find(|&c| start.chars().take_while(|&x| x == c).count() >= 3);
        match (fence, mark) {
            (None, Some(c)) => fence = Some(c),
            (Some(open), Some(c)) if open == c => fence = None,
            _ => {}
        }
        if fence.is_some() || mark.is_some() || line.starts_with("    ") || line.starts_with('\t') {
            out.push_str(line);
            continue;
        }
        let mut in_code = false;
        let mut rest = line;
        while let Some(at) = rest.find(['`', '!']) {
            let (before, from) = rest.split_at(at);
            out.push_str(before);
            let escaped = before.ends_with('\\');
            if from.starts_with('`') {
                in_code ^= !escaped;
                out.push('`');
                rest = from.get(1..).unwrap_or_default();
            } else if let Some(after) = from.strip_prefix("![")
                && !in_code
                && !escaped
                && (after.contains("](") || after.contains("]["))
            {
                out.push_str("![Picture not included: ");
                rest = after;
            } else {
                out.push('!');
                rest = from.get(1..).unwrap_or_default();
            }
        }
        out.push_str(rest);
    }
    out
}

/// Every character the blocks would draw.
fn drawn_text(blocks: &[FBlock], out: &mut String) {
    for block in blocks {
        match block {
            FBlock::Para(p) => {
                for s in spans(&p.inlines, false) {
                    out.extend(s.text.chars().filter(|c| !matches!(c, '\n' | '\t')));
                }
            }
            FBlock::Table(t) => t.rows.iter().flatten().for_each(|cell| drawn_text(&cell.blocks, out)),
        }
    }
}

/// The bookmarks: each heading under the last one of a higher level.
fn outline(doc: &mut Document, headings: &[Heading], pages: &[ObjRef]) -> Result<(), CreateError> {
    if headings.is_empty() {
        return Ok(());
    }
    let invalid = |e: pdfcraft_cos::CosError| CreateError::Invalid(e.to_string());
    let root = doc.add(Dict::new());
    let items: Vec<ObjRef> = headings.iter().map(|_| doc.add(Dict::new())).collect();
    // The parent of each item (`None`: the root), from the levels.
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); headings.len()];
    let mut top = Vec::new();
    for (i, heading) in headings.iter().enumerate() {
        while open.last().is_some_and(|(level, _)| *level >= heading.level) {
            open.pop();
        }
        match open.last() {
            Some(&(_, parent)) => {
                if let Some(list) = children.get_mut(parent) {
                    list.push(i);
                }
            }
            None => top.push(i),
        }
        open.push((heading.level, i));
    }
    let link = |doc: &mut Document, parent: ObjRef, kids: &[usize]| -> Result<(), CreateError> {
        for (k, &i) in kids.iter().enumerate() {
            let (Some(&item), Some(heading)) = (items.get(i), headings.get(i)) else { continue };
            let sibling = |at: Option<usize>| at.and_then(|at| kids.get(at)).and_then(|&j| items.get(j)).copied();
            let (before, after) = (sibling(k.checked_sub(1)), sibling(k.checked_add(1)));
            let page = pages.get(heading.page).copied();
            doc.update_dict(item, |d| {
                d.set(b"Title".to_vec(), PdfString::text(&heading.title));
                d.set(b"Parent".to_vec(), Object::Ref(parent));
                if let Some(page) = page {
                    d.set(
                        b"Dest".to_vec(),
                        Object::Array(vec![Object::Ref(page), Object::name("XYZ"), Object::Null, Object::Real(heading.top), Object::Null]),
                    );
                }
                if let Some(before) = before {
                    d.set(b"Prev".to_vec(), Object::Ref(before));
                }
                if let Some(after) = after {
                    d.set(b"Next".to_vec(), Object::Ref(after));
                }
            })
            .map_err(invalid)?;
        }
        let ends = kids.first().zip(kids.last()).and_then(|(&a, &b)| Some((*items.get(a)?, *items.get(b)?)));
        if let Some((first, last)) = ends {
            doc.update_dict(parent, |d| {
                d.set(b"First".to_vec(), Object::Ref(first));
                d.set(b"Last".to_vec(), Object::Ref(last));
            })
            .map_err(invalid)?;
        }
        Ok(())
    };
    link(doc, root, &top)?;
    for (i, kids) in children.iter().enumerate() {
        if let Some(&item) = items.get(i)
            && !kids.is_empty()
        {
            link(doc, item, kids)?;
            // Closed: a negative count of the children.
            let count = -i64::try_from(kids.len()).unwrap_or(i64::MAX);
            doc.update_dict(item, |d| d.set(b"Count".to_vec(), Object::Int(count))).map_err(invalid)?;
        }
    }
    let count = i64::try_from(top.len()).unwrap_or(i64::MAX);
    doc.update_dict(root, |d| {
        d.set(b"Type".to_vec(), Object::name("Outlines"));
        d.set(b"Count".to_vec(), Object::Int(count));
    })
    .map_err(invalid)?;
    let catalog = doc.root().ok_or_else(|| CreateError::Invalid("the new document has no catalog".into()))?;
    doc.update_dict(catalog, |d| d.set(b"Outlines".to_vec(), Object::Ref(root))).map_err(invalid)
}

/// The Markdown `text` set on pages of `page` size with 1-inch margins. `title` is the document's
/// title when the text opens with no first-level heading.
pub fn from_markdown(title: &str, text: &str, page: (f64, f64)) -> Result<Document, CreateError> {
    if text.len() > MAX_MARKDOWN_BYTES {
        return Err(CreateError::Invalid(format!("the Markdown file is larger than {} MiB", MAX_MARKDOWN_BYTES / (1024 * 1024))));
    }
    let flow = craft_markdown::parse(&mark_pictures(text));
    let mut drawn = String::new();
    drawn_text(&flow.blocks, &mut drawn);
    let mut doc = Document::new_empty();
    let fonts = if pdfcraft_fonts::first_undrawable(&drawn).is_none() {
        Fonts { standard: FACES.iter().map(|(face, std, _)| (*face, TextFont::standard(&mut doc, *std))).collect(), inter: None }
    } else {
        if let Some((_, c)) = text_font::first_missing(&drawn) {
            // Name the line of the file it stands on.
            let line = text.split('\n').position(|l| l.contains(c)).map_or(1, |i| i + 1);
            return Err(CreateError::Invalid(text_font::undrawable_message(line, c)));
        }
        Fonts { standard: Vec::new(), inter: Some(TextFont::inter(&mut doc)?) }
    };
    let mut layout = Layout { fonts, size: page, sheets: Vec::new(), y: 0.0, headings: Vec::new() };
    layout.new_page()?;
    layout.blocks(&flow.blocks)?;

    let resources = layout.fonts.resources();
    let mut tree = Pages::of(&doc)?;
    let mut pages = Vec::new();
    for sheet in &layout.sheets {
        tree.add(&mut doc, page.0, page.1, resources.clone(), Some(sheet.content.clone()));
        let Some(added) = tree.last() else { continue };
        pages.push(added);
        let annots: Vec<Object> = sheet
            .links
            .iter()
            .map(|(rect, uri)| {
                let mut action = Dict::new();
                action.set(b"S".to_vec(), Object::name("URI"));
                action.set(b"URI".to_vec(), Object::String(PdfString::literal(uri.as_bytes().to_vec())));
                let mut annot = Dict::new();
                annot.set(b"Type".to_vec(), Object::name("Annot"));
                annot.set(b"Subtype".to_vec(), Object::name("Link"));
                annot.set(b"Rect".to_vec(), Object::Array(rect.iter().map(|v| Object::Real(*v)).collect()));
                annot.set(b"Border".to_vec(), Object::Array(vec![0.into(), 0.into(), 0.into()]));
                annot.set(b"A".to_vec(), Object::Dict(action));
                Object::Ref(doc.add(annot))
            })
            .collect();
        if !annots.is_empty() {
            doc.update_dict(added, |d| d.set(b"Annots".to_vec(), Object::Array(annots))).map_err(|e| CreateError::Invalid(e.to_string()))?;
        }
    }
    tree.finish(&mut doc)?;
    outline(&mut doc, &layout.headings, &pages)?;
    let heading = layout.headings.first().filter(|h| h.level == 1).map(|h| h.title.as_str());
    set_title(&mut doc, heading.unwrap_or(title));
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LETTER;

    fn made(text: &str) -> Document {
        from_markdown("file", text, LETTER).unwrap()
    }

    fn pages(doc: &Document) -> Vec<Dict> {
        let catalog = doc.get(doc.root().unwrap());
        let tree = doc.get(catalog.as_dict().unwrap().reference(b"Pages").unwrap());
        let kids = tree.as_dict().unwrap().get(b"Kids").unwrap().as_array().unwrap().clone();
        kids.iter().map(|k| doc.dict(k).unwrap()).collect()
    }

    /// Everything a page shows, one `Tj` string after another.
    fn shown(doc: &Document, page: &Dict) -> String {
        let contents = doc.get(page.reference(b"Contents").unwrap());
        let Object::Stream(stream) = &*contents else { panic!("no content stream") };
        let bytes = stream.decoded().unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn headings_lists_tables_code_and_links_are_laid_out() {
        let doc = made(concat!(
            "# Report\n\nSome **bold**, *slanted*, ~~gone~~ and [a link](https://example.org/x) and [local](other.md).\n\n",
            "## Items\n\n1. one\n2. two\n   - inner\n\n> quoted\n\n```\nlet x = 1;\n```\n\n",
            "| Name | Total |\n|---|---|\n| Ada | 3 |\n\n![a chart](chart.png)\n\n---\n"
        ));
        let pages = pages(&doc);
        assert_eq!(pages.len(), 1);
        let text = shown(&doc, &pages[0]);
        assert!(!text.contains("chart.png"), "{text}");
        assert_eq!(
            mark_pictures("a ![x](y) `![x](y)` \\![x](y)\n```\n![x](y)\n```"),
            "a ![Picture not included: x](y) `![x](y)` \\![x](y)\n```\n![x](y)\n```"
        );
        for said in [
            "(Report)",
            "(bold)",
            "(slanted)",
            "(gone)",
            "(1.)",
            "(2.)",
            "(inner)",
            "(quoted)",
            "(let x = 1;)",
            "(Ada)",
            "Picture not included: a chart",
        ] {
            assert!(text.contains(said), "{said}: {text}");
        }
        // Markup is not text, and only the web link can be followed.
        assert!(!text.contains("**") && !text.contains("](") && !text.contains("chart.png"), "{text}");
        assert_eq!(pages[0].get(b"Annots").unwrap().as_array().unwrap().len(), 1);
        let catalog = doc.get(doc.root().unwrap());
        let outlines = doc.get(catalog.as_dict().unwrap().reference(b"Outlines").unwrap());
        let first = doc.get(outlines.as_dict().unwrap().reference(b"First").unwrap());
        assert!(first.as_dict().unwrap().get(b"First").is_some(), "Items is under Report");
    }

    #[test]
    fn long_text_runs_on_to_more_pages_and_long_words_are_broken() {
        let long = "word ".repeat(3000);
        assert!(pages(&made(&long)).len() > 2);
        let unbroken = "x".repeat(20_000);
        assert!(pages(&made(&unbroken)).len() > 1);
        let tall = format!("| a | b |\n|---|---|\n| {long} | 1 |\n");
        assert!(pages(&made(&tall)).len() > 2, "a row taller than a page is divided");
        let wide = format!("{}|\n{}|\n{}|\n", "| h ".repeat(40), "|---".repeat(40), "| c ".repeat(40));
        assert!(!pages(&made(&wide)).is_empty());
    }

    #[test]
    fn letters_beyond_helvetica_use_the_bundled_face_and_others_are_refused() {
        assert_eq!(pages(&made("# Ζεύς\n\n**Привет**")).len(), 1);
        let err = from_markdown("t", "fine\n\n漢", LETTER).err().unwrap();
        assert!(err.to_string().contains("line 3"), "{err}");
        assert!(from_markdown("t", &"a".repeat(MAX_MARKDOWN_BYTES + 1), LETTER).is_err());
        assert_eq!(pages(&made("")).len(), 1, "an empty file is one empty page");
    }

    #[test]
    fn hostile_nesting_and_markup_make_a_document_or_an_error() {
        for text in ["> ".repeat(2000), "- ".repeat(2000), format!("{}x", "*".repeat(5000)), "[".repeat(5000), "|".repeat(5000), "# ".repeat(100)] {
            let _ = from_markdown("t", &text, LETTER);
        }
        let _ = from_markdown("t", "tiny page\n\n| a | b |\n|---|---|\n| 1 | 2 |", (80.0, 80.0));
    }
}
