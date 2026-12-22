//! Compare files: the text differences between two open documents, a report, and the
//! differences marked as comments in the newer one.

use std::collections::HashMap;
use std::sync::Arc;

use pdfcraft_cos::ObjRef;

pub use pdfcraft_compare::{Change, Comparison, Kind, Options as WordOptions, Side};
// How far Office export reads into form XObjects; `OfficeExport::truncated_pages` lists the pages
// that draw more.
pub use pdfcraft_edit::{MAX_FORM_DEPTH, MAX_FORM_VISITS};

use crate::{DocId, Edit, EditError, Markup, NewAnnotation, NoteIcon, Session, Shape};

/// Most bytes of encoded pictures one Office export prepares, counting each image object once
/// (the Word and PowerPoint writers keep at most 512 MiB of them as well).
pub const MAX_EXPORT_IMAGE_BYTES: usize = 512 << 20;

/// One page of a visual compare ([`Session::compare_visual_pages`]).
#[derive(Clone, Debug, PartialEq)]
pub struct VisualPage {
    /// 0-based page.
    pub page: usize,
    /// Where the newer page looks different, as user-space boxes in the newer document.
    pub regions: Vec<[f64; 4]>,
    /// How alike the two renderings look ([`pdfcraft_compare::structural_similarity`]): 1 for
    /// the same picture, lower the more they differ. `None` when the page was not compared: a
    /// render failed or the two pages render at different sizes.
    pub similarity: Option<f64>,
}

/// Each scored page of a visual compare: the newer document's page (0-based) and its structural
/// similarity, `None` as in [`VisualPage::similarity`].
pub type PageSimilarity = Vec<(usize, Option<f64>)>;

/// Acrobat's compare colours: replaced blue, inserted green, deleted red.
pub fn colour(kind: Kind) -> crate::Rgb {
    match kind {
        Kind::Replaced => [0.2, 0.45, 0.95],
        Kind::Inserted => [0.2, 0.75, 0.3],
        Kind::Deleted => [0.9, 0.25, 0.25],
    }
}

/// What a visual difference is, as far as the comparison can tell: a region that overlaps a
/// comment (markup) annotation present in only one of the two files (added, removed, moved or edited), or any
/// other change in how the page looks (images, formatting, background and header/footer changes
/// are not told apart and stay `Other`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualCause {
    Annotation,
    Other,
}

impl VisualCause {
    pub fn label(self) -> &'static str {
        match self {
            Self::Annotation => "annotation",
            Self::Other => "other",
        }
    }
}

/// One visual difference: pages 0-based and each document's own, the box in the newer file's
/// user space, and what the region overlaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualRegion {
    pub old_page: usize,
    pub page: usize,
    pub rect: [f64; 4],
    /// The same region on the older page, in its user space: not `rect` when the two pages
    /// differ in size, rotation or boxes.
    pub old_rect: [f64; 4],
    pub cause: VisualCause,
}

/// Most comment annotations of one page that Compare files matches between the two files.
pub const MAX_COMPARED_ANNOTATIONS: usize = 2000;

/// Text recognized on the scanned pages of the two compared documents
/// ([`Session::scan_ocr_job`](crate::Session::scan_ocr_job)), which the comparison reads along
/// with each document's own text. Neither document is changed. The default reads none.
#[derive(Clone, Debug, Default)]
pub struct ScanText {
    pub old: Vec<crate::ocr::OcrPage>,
    pub new: Vec<crate::ocr::OcrPage>,
}

impl ScanText {
    /// Whether any word was recognized in either document.
    pub fn is_empty(&self) -> bool {
        self.old.iter().chain(&self.new).all(|p| p.words.is_empty())
    }
}

/// `words` with those recognized in `found` put on their pages (a recognized page has no text of
/// its own, so each page keeps its reading order).
fn with_scan_words(mut words: Vec<pdfcraft_compare::Word>, found: &[crate::ocr::OcrPage]) -> Vec<pdfcraft_compare::Word> {
    for page in found {
        words.extend(page.words.iter().map(|w| {
            let [x, y] = w.origin;
            let corners = [[x, y], [x + w.across[0], y + w.across[1]], [x + w.up[0], y + w.up[1]]];
            let far = [x + w.across[0] + w.up[0], y + w.across[1] + w.up[1]];
            let rect = corners.iter().fold([far[0], far[1], far[0], far[1]], |r, c| [r[0].min(c[0]), r[1].min(c[1]), r[2].max(c[0]), r[3].max(c[1])]);
            pdfcraft_compare::Word { text: w.text.clone(), page: page.page, rect }
        }));
    }
    words.sort_by_key(|w| w.page);
    words
}

/// A visual difference: old page, new page, its box on the new page and on the old one.
type VisualPair = (usize, usize, [f64; 4], [f64; 4]);

/// One compared page pair: the newer page, how alike the renderings are and where they differ.
struct RenderedPair {
    page: usize,
    similarity: Option<f64>,
    regions: Vec<VisualPair>,
}

/// A 1-based, inclusive range of pages of one document for Compare files ("Pages N to M").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRange {
    pub from: usize,
    pub to: usize,
}

impl PageRange {
    /// The 0-based pages this range covers in a document of `count` pages, or why it can't.
    /// Nothing is clamped: a range that starts below 1, ends before it starts or reaches past
    /// the last page is refused (as neighbouring page arguments are), saying what is allowed.
    pub fn resolve(self, count: usize) -> Result<std::ops::Range<usize>, EditError> {
        let bad = |why: String| EditError::Compare(why);
        let pages = if count == 1 { "page" } else { "pages" };
        if self.from < 1 || self.to < 1 {
            return Err(bad(format!("page range {} to {} is invalid: pages start at 1", self.from, self.to)));
        }
        if self.from > self.to {
            return Err(bad(format!("page range {} to {} is invalid: the first page is after the last", self.from, self.to)));
        }
        if self.to > count {
            return Err(bad(format!("page range {} to {} is out of range: the document has {count} {pages}", self.from, self.to)));
        }
        Ok(self.from - 1..self.to)
    }
}

/// The kinds of change Compare files tells apart: the three kinds of text change, and visual
/// differences (regions that look different). The comparison reads words and pixels only, so
/// images, annotations, formatting and background or header/footer changes are not separate
/// kinds: each one is a visual difference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeKinds {
    pub replaced: bool,
    pub inserted: bool,
    pub deleted: bool,
    pub visual: bool,
}

impl Default for ChangeKinds {
    fn default() -> Self {
        Self::all()
    }
}

impl ChangeKinds {
    /// The names a filter accepts, as `kinds` lists them.
    pub const NAMES: [&'static str; 4] = ["replaced", "inserted", "deleted", "visual"];

    /// Every kind (the default: nothing is hidden).
    pub fn all() -> Self {
        Self { replaced: true, inserted: true, deleted: true, visual: true }
    }

    pub fn is_all(self) -> bool {
        self == Self::all()
    }

    pub fn is_empty(self) -> bool {
        !(self.replaced || self.inserted || self.deleted || self.visual)
    }

    /// Whether text changes of `kind` pass the filter.
    pub fn wants(self, kind: Kind) -> bool {
        match kind {
            Kind::Replaced => self.replaced,
            Kind::Inserted => self.inserted,
            Kind::Deleted => self.deleted,
        }
    }

    /// The names of the kinds that pass, in [`ChangeKinds::NAMES`] order.
    pub fn names(self) -> Vec<&'static str> {
        [self.replaced, self.inserted, self.deleted, self.visual].iter().zip(Self::NAMES).filter(|(on, _)| **on).map(|(_, n)| n).collect()
    }

    /// The kinds named in `names` (case and surrounding spaces ignored). An empty list or a name
    /// that is not a kind is refused, and the error lists the names allowed.
    pub fn parse<S: AsRef<str>>(names: &[S]) -> Result<Self, EditError> {
        let allowed = Self::NAMES.join(", ");
        if names.is_empty() {
            return Err(Self::empty_error());
        }
        let mut k = Self { replaced: false, inserted: false, deleted: false, visual: false };
        for n in names {
            match n.as_ref().trim().to_ascii_lowercase().as_str() {
                "replaced" => k.replaced = true,
                "inserted" => k.inserted = true,
                "deleted" => k.deleted = true,
                "visual" => k.visual = true,
                _ => return Err(EditError::Compare(format!("unknown kind of change \"{}\": the kinds are {allowed}", n.as_ref().trim()))),
            }
        }
        Ok(k)
    }

    /// The error for a filter that passes nothing.
    pub fn empty_error() -> EditError {
        EditError::Compare(format!("kinds is empty: name at least one of {}", Self::NAMES.join(", ")))
    }

    /// `c` with only the text changes this filter passes.
    pub fn filter(self, mut c: Comparison) -> Comparison {
        c.changes.retain(|ch| self.wants(ch.kind));
        c
    }
}

/// Merge word boxes into rectangles, keeping each rectangle on a single page. Rectangles are
/// never merged across a page boundary, so a change that spans pages keeps one rectangle per
/// page instead of attaching later-page rectangles to the first page.
fn rects_for_words(words: &[pdfcraft_compare::Word]) -> (Vec<[f64; 4]>, Vec<usize>) {
    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut pages: Vec<usize> = Vec::new();
    for w in words {
        let r = w.rect;
        if let Some(last) = out.last_mut() {
            let last_page = pages.last().copied().unwrap_or(w.page);
            if last_page == w.page
                && (last[1] - r[1]).abs() < (r[3] - r[1]).max(1.0) * 0.5
                && r[0] - last[2] < (r[3] - r[1]).max(4.0) * 2.0
                && r[0] >= last[0] - 1.0
            {
                last[0] = last[0].min(r[0]);
                last[1] = last[1].min(r[1]);
                last[2] = last[2].max(r[2]);
                last[3] = last[3].max(r[3]);
                continue;
            }
        }
        out.push(r);
        pages.push(w.page);
    }
    (out, pages)
}

fn rects_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// The first run of `text`'s words at or after `from` that reads as `text` and, for a change
/// with a position, sits where the change was found: on its page and inside its rectangles (or
/// its anchor). `None` when the document holds no such run.
fn find_run(words: &[pdfcraft_compare::Word], text: &str, from: usize, page: usize, rects: &[[f64; 4]], near: Option<[f64; 4]>) -> Option<usize> {
    let wanted: Vec<&str> = text.split_whitespace().collect();
    let count = wanted.len();
    if count == 0 || count > words.len() || from > words.len() - count {
        return None;
    }
    let positional = !rects.is_empty() || near.is_some();
    (from..=words.len() - count).find(|&start| {
        let run = &words[start..start + count];
        run.iter().zip(&wanted).all(|(word, text)| word.text == *text)
            && run[0].page == page
            && (!positional
                || if rects.is_empty() {
                    near.is_some_and(|anchor| rects_overlap(run[0].rect, anchor))
                } else {
                    run.iter().all(|word| rects.iter().any(|rect| rects_overlap(word.rect, *rect)))
                })
    })
}

/// The words of `doc` a comparison of the pages `sel` (0-based; empty: every page) reads: its
/// own text on those pages and what was recognized on its scanned ones.
fn compared_words(doc: &crate::Document, sel: &[usize], found: &[crate::ocr::OcrPage]) -> Vec<pdfcraft_compare::Word> {
    let mut words = with_scan_words(doc.words_on_pages(sel), found);
    if !sel.is_empty() {
        words.retain(|w| sel.contains(&w.page));
    }
    words
}

/// The visual differences of each (old page, new page) pair, rendered at `dpi`.
/// Similarity is scored only when `score` is set.
fn visual_of_pairs(
    a: &crate::Document,
    b: &crate::Document,
    dpi: f32,
    pairs: impl Iterator<Item = (usize, usize)>,
    score: bool,
) -> Vec<RenderedPair> {
    let renderer = |d: &crate::Document| {
        pdfcraft_render::PageRenderer::new(
            d.bytes.clone(),
            pdfcraft_render::RenderConfig { password: d.password.as_deref().map(Arc::from), ..Default::default() },
        )
    };
    let (mut ra, mut rb) = (renderer(a), renderer(b));
    let scale = dpi.clamp(18.0, 150.0) / 72.0;
    let mut out = Vec::new();
    for (old_page, page) in pairs {
        let (Some(info), Some(old_info)) = (b.info.pages.get(page), a.info.pages.get(old_page)) else { continue };
        let x = ra.render(pdfcraft_render::RenderRequest { page: old_page, scale, ..Default::default() });
        let y = rb.render(pdfcraft_render::RenderRequest { page, scale, ..Default::default() });
        let mut entry = RenderedPair { page, similarity: None, regions: Vec::new() };
        if x.error.is_some() || y.error.is_some() {
            out.push(entry);
            continue;
        }
        if score {
            entry.similarity = pdfcraft_compare::structural_similarity((&x.rgba, x.width, x.height), (&y.rgba, y.width, y.height));
        }
        let s = y.width as f32 / info.width.max(1e-3);
        let old_s = x.width as f32 / old_info.width.max(1e-3);
        // The older rendering was sampled at the same relative position.
        let (kx, ky) = (x.width as f32 / y.width.max(1) as f32, x.height as f32 / y.height.max(1) as f32);
        let user = |page: &pdfcraft_render::PageInfo, s: f32, [x0, y0, x1, y1]: [f32; 4]| {
            let p = page.view_to_user(x0 / s, y0 / s);
            let q = page.view_to_user(x1 / s, y1 / s);
            [p[0].min(q[0]) as f64, p[1].min(q[1]) as f64, p[0].max(q[0]) as f64, p[1].max(q[1]) as f64]
        };
        for r in pdfcraft_compare::visual_regions((&y.rgba, y.width, y.height), (&x.rgba, x.width, x.height), 24) {
            let r = r.map(|v| v as f32);
            let on_old = [r[0] * kx, r[1] * ky, r[2] * kx, r[3] * ky];
            entry.regions.push((old_page, page, user(info, s, r), user(old_info, old_s, on_old)));
        }
        out.push(entry);
    }
    out
}

impl crate::Document {
    /// Standards ▸ Verify PDF/A: the rules the document breaks for `level`.
    ///
    /// The checks read the object graph. A document whose objects could not be read (opened
    /// read-only) was not checked, so it is an error rather than an empty list: no problems found
    /// must not be said of a file nobody looked at (ISO 19005-2 clause 6 rules are about the file's
    /// objects).
    pub fn pdfa_verify(&self, level: pdfcraft_preflight::Level) -> Result<Vec<pdfcraft_preflight::Issue>, EditError> {
        let editor = self.editor.as_ref().ok_or_else(|| {
            let why = self.read_only_reason.as_deref().unwrap_or("its structure could not be read");
            EditError::Invalid(format!("the document's objects could not be read ({why}), so it was not checked for {}", level.label()))
        })?;
        Ok(pdfcraft_preflight::verify(&editor.cos, level))
    }

    /// Standards ▸ Verify PDF/X: what the document declares and what stands between it and the
    /// PDF/X family `family` (the one it declares when `None`). Reads the file; claims nothing.
    pub fn pdfx_verify(&self, family: Option<pdfcraft_preflight::pdfx::Family>) -> pdfcraft_preflight::pdfx::Report {
        match &self.editor {
            Some(e) => pdfcraft_preflight::pdfx::verify(&e.cos, family),
            None => pdfcraft_preflight::pdfx::Report {
                version: None,
                conformance: None,
                declared: None,
                checked: family,
                findings: vec![pdfcraft_preflight::pdfx::Finding {
                    rule: "document",
                    message: "The document has no object graph to check.".into(),
                    page: None,
                }],
            },
        }
    }

    /// The standards the document declares (Standards panel).
    pub fn standards(&self) -> pdfcraft_preflight::Declared {
        self.editor.as_ref().map(|e| pdfcraft_preflight::declared(&e.cos)).unwrap_or_default()
    }

    /// Every word of the document in reading order, with page and box.
    pub fn words(&self) -> Vec<pdfcraft_compare::Word> {
        self.words_on_pages(&[])
    }

    /// [`Self::words`] of the 0-based `pages` only (every page when empty): pages not
    /// selected are skipped before any text is extracted from them.
    pub fn words_on_pages(&self, pages: &[usize]) -> Vec<pdfcraft_compare::Word> {
        let config = pdfcraft_render::RenderConfig { password: self.password.as_deref().map(Arc::from), ..Default::default() };
        let mut r = pdfcraft_render::PageRenderer::new(self.bytes.clone(), config);
        let mut out = Vec::new();
        for (page, info) in self.info.pages.iter().enumerate() {
            if !pages.is_empty() && !pages.contains(&page) {
                continue;
            }
            let res = r.render(pdfcraft_render::RenderRequest { page, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() });
            if let Some(t) = res.text {
                out.extend(crate::js::page_words(&t, info).into_iter().map(|(text, rect)| pdfcraft_compare::Word { text, page, rect }));
            }
        }
        out
    }
}

impl Session {
    /// Compare files: the text differences from document `old` to document `new`. The result
    /// carries both documents' text, so both must allow copying it.
    pub fn compare(&self, old: DocId, new: DocId) -> Result<Comparison, EditError> {
        self.compare_pages(old, new, &[])
    }

    /// [`Session::compare`], restricted to the 0-based `pages` (every page when empty):
    /// words on other pages take no part in the diff.
    pub fn compare_pages(&self, old: DocId, new: DocId, pages: &[usize]) -> Result<Comparison, EditError> {
        self.compare_selected(old, new, (pages, pages), WordOptions::default(), &ScanText::default())
    }

    /// [`Session::compare`] of only the pages in `old_range` of `old` and `new_range` of `new`
    /// (`None`: every page). Only the words on those pages are compared; the pages in the result
    /// are the documents' own (page 7 is page 7, not renumbered from the range), and the word
    /// counts are of the compared pages. An invalid range is an error ([`PageRange::resolve`]).
    pub fn compare_in(&self, old: DocId, new: DocId, old_range: Option<PageRange>, new_range: Option<PageRange>) -> Result<Comparison, EditError> {
        self.compare_in_with(old, new, old_range, new_range, false)
    }

    /// [`Session::compare_in`]; with `ignore_case`, words that differ only in letter case are not
    /// changes (the words in the changes keep their own text). The visual comparison is unaffected.
    pub fn compare_in_with(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        ignore_case: bool,
    ) -> Result<Comparison, EditError> {
        self.compare_in_options(old, new, old_range, new_range, WordOptions { ignore_case, ignore_punctuation: false })
    }

    /// [`Session::compare_in`] with the word differences `options` names left out (case, sentence
    /// punctuation). The words in the changes keep their own text; the visual comparison is unaffected.
    pub fn compare_in_options(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        options: WordOptions,
    ) -> Result<Comparison, EditError> {
        self.compare_in_scans(old, new, old_range, new_range, options, &ScanText::default())
    }

    /// [`Session::compare_in_options`] that also reads the text recognized on scanned pages.
    pub fn compare_in_scans(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        options: WordOptions,
        scans: &ScanText,
    ) -> Result<Comparison, EditError> {
        let (old_pages, new_pages) = self.range_pages(old, new, old_range, new_range)?;
        self.compare_selected(old, new, (&old_pages, &new_pages), options, scans)
    }

    /// The 0-based pages each range names (empty, meaning every page, without a range).
    fn range_pages(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<(Vec<usize>, Vec<usize>), EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        let list = |range: Option<PageRange>, count: usize| -> Result<Vec<usize>, EditError> {
            Ok(range.map(|r| r.resolve(count)).transpose()?.map(Iterator::collect).unwrap_or_default())
        };
        Ok((list(old_range, a.info.pages.len())?, list(new_range, b.info.pages.len())?))
    }

    /// The text comparison of the selected pages of each document (0-based; empty: every page).
    fn compare_selected(
        &self,
        old: DocId,
        new: DocId,
        (old_sel, new_sel): (&[usize], &[usize]),
        options: WordOptions,
        scans: &ScanText,
    ) -> Result<Comparison, EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        a.check_copying()?;
        b.check_copying()?;
        let (old_words, new_words) = (compared_words(a, old_sel, &scans.old), compared_words(b, new_sel, &scans.new));
        let mut c = pdfcraft_compare::compare_options(&old_words, &new_words, options);
        // A selection without words has no neighbour to place a change by: put it on the
        // selection's first page rather than page 1.
        for (words, sel, side) in [(&old_words, old_sel, 0), (&new_words, new_sel, 1)] {
            if let (true, Some(&first)) = (words.is_empty(), sel.first()) {
                for ch in &mut c.changes {
                    let s = if side == 0 { &mut ch.old } else { &mut ch.new };
                    (s.page, s.last_page) = (first, first);
                }
            }
        }
        // With different pages selected in each file, a page number of one says nothing about the
        // other: the changes keep the anchors the comparison gave them.
        let new_pages = b.info.pages.len();
        for ch in c.changes.iter_mut().filter(|_| old_sel == new_sel) {
            // A deletion keeps the newer document's own anchor when it has one. Otherwise it goes
            // on the old page when the newer document has that page, or else on the newer
            // document's last page, at its top left.
            if ch.new.rects.is_empty() && ch.new.near.is_none() {
                let wanted = if new_words.is_empty() && !new_sel.is_empty() { ch.new.page } else { ch.old.page };
                let page = wanted.min(new_pages.saturating_sub(1));
                ch.new.page = page;
                ch.new.near = if ch.old.page == page { ch.old.rects.first().copied() } else { None };
                if ch.new.near.is_none() {
                    ch.new.near = b.info.pages.get(page).map(|info| info.crop.map(f64::from));
                }
            }
            if ch.old.rects.is_empty() {
                ch.old.page = ch.new.page;
                if ch.old.near.is_none() {
                    ch.old.near = ch.new.rects.first().copied();
                }
            }
        }
        Ok(c)
    }

    /// Visual compare: regions where page n of `new` looks different from page n of `old`
    /// (rendered at `dpi`), as (page, user-space box in `new`). Every shared page is
    /// compared.
    pub fn compare_visual(&self, old: DocId, new: DocId, dpi: f32) -> Result<Vec<(usize, [f64; 4])>, EditError> {
        self.compare_visual_on_pages(old, new, dpi, &[])
    }

    /// [`Session::compare_visual`] of the 0-based `pages` only (every shared page when
    /// empty): pages not selected are skipped before any of them is rendered.
    pub fn compare_visual_on_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize]) -> Result<Vec<(usize, [f64; 4])>, EditError> {
        let pages = self.visual_pages(old, new, dpi, pages, false)?;
        Ok(pages.into_iter().flat_map(|p| p.regions.into_iter().map(move |r| (p.page, r))).collect())
    }

    /// [`Session::compare_visual_on_pages`] page by page, with each page's structural
    /// similarity: one entry for every selected page both documents have, in order.
    pub fn compare_visual_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize]) -> Result<Vec<VisualPage>, EditError> {
        self.visual_pages(old, new, dpi, pages, true)
    }

    /// The visual compare by page number, scoring each page's similarity only when `score` is set.
    fn visual_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize], score: bool) -> Result<Vec<VisualPage>, EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        let shared = a.info.pages.len().min(b.info.pages.len());
        let pairs = (0..shared).filter(|p| pages.is_empty() || pages.contains(p)).map(|p| (p, p));
        Ok(visual_of_pairs(a, b, dpi, pairs, score)
            .into_iter()
            .map(|p| VisualPage { page: p.page, regions: p.regions.into_iter().map(|(_, _, rect, _)| rect).collect(), similarity: p.similarity })
            .collect())
    }

    /// [`Session::compare_visual`] of page ranges: the pages of the ranges are paired by position
    /// (`old_range.from + k` with `new_range.from + k`, for as many pairs as the shorter range
    /// has; no range: the whole document, so page n with page n; a range for one file only: the
    /// other file's same page numbers). Returns (old page, new page,
    /// user-space box in `new`), pages 0-based and the documents' own.
    pub fn compare_visual_in(
        &self,
        old: DocId,
        new: DocId,
        dpi: f32,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<Vec<(usize, usize, [f64; 4])>, EditError> {
        let compared = self.visual_pairs(old, new, dpi, old_range, new_range, false)?;
        Ok(compared.into_iter().flat_map(|p| p.regions).map(|(o, n, rect, _)| (o, n, rect)).collect())
    }

    /// [`Session::compare_visual_in`] with each region's box on the older page as well.
    fn visual_pairs(
        &self,
        old: DocId,
        new: DocId,
        dpi: f32,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        score: bool,
    ) -> Result<Vec<RenderedPair>, EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        // With a range for one file only, the other file's pages are paired by page number: the
        // same pages (as far as it has them), not its first pages.
        let pages_of = |range: Option<PageRange>, other: Option<PageRange>, count: usize| -> Result<std::ops::Range<usize>, EditError> {
            match (range, other) {
                (Some(r), _) => r.resolve(count),
                (None, Some(o)) => o.resolve(usize::MAX).map(|p| p.start.min(count)..p.end.min(count)),
                (None, None) => Ok(0..count),
            }
        };
        let old_pages = pages_of(old_range, new_range, a.info.pages.len())?;
        let new_pages = pages_of(new_range, old_range, b.info.pages.len())?;
        Ok(visual_of_pairs(a, b, dpi, old_pages.zip(new_pages), score))
    }

    /// [`Session::compare_visual_in`] telling which regions are comment annotation changes: a
    /// region is [`VisualCause::Annotation`] when it overlaps (by `/Rect`, one point of slack) a
    /// comment (markup) annotation of the old or the new page that the other page lacks, matched
    /// on subtype, contents and rectangle rounded to a whole point. Only the annotations
    /// `DocInfo::annotations` lists count (not form fields, links, popups or media), and at most
    /// [`MAX_COMPARED_ANNOTATIONS`] per page are matched (the rest are ignored, so their
    /// regions stay `Other`). Each page pair is matched once, in time linear in its annotations.
    pub fn compare_visual_regions_in(
        &self,
        old: DocId,
        new: DocId,
        dpi: f32,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<Vec<VisualRegion>, EditError> {
        Ok(self.visual_regions_of(old, new, dpi, old_range, new_range, false)?.0)
    }

    /// [`Session::compare_visual_regions_in`] with each compared page's structural similarity.
    pub fn compare_visual_scored_in(
        &self,
        old: DocId,
        new: DocId,
        dpi: f32,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<(Vec<VisualRegion>, PageSimilarity), EditError> {
        self.visual_regions_of(old, new, dpi, old_range, new_range, true)
    }

    fn visual_regions_of(
        &self,
        old: DocId,
        new: DocId,
        dpi: f32,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        score: bool,
    ) -> Result<(Vec<VisualRegion>, PageSimilarity), EditError> {
        let compared = self.visual_pairs(old, new, dpi, old_range, new_range, score)?;
        let similarity: PageSimilarity = compared.iter().map(|p| (p.page, p.similarity)).collect();
        let regions = compared.into_iter().flat_map(|p| p.regions);
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        type Key<'a> = (&'a str, Option<&'a str>, [i64; 4]);
        fn keyed(d: &crate::Document, page: usize) -> Vec<(Key<'_>, [f64; 4])> {
            d.info
                .annotations
                .iter()
                .filter(|x| x.page == page)
                .take(MAX_COMPARED_ANNOTATIONS)
                .map(|x| ((x.subtype.as_str(), x.contents.as_deref(), x.rect.map(|v| v.round() as i64)), x.rect.map(f64::from)))
                .collect()
        }
        fn unmatched<'a>(mine: &[(Key<'a>, [f64; 4])], other: &[(Key<'a>, [f64; 4])]) -> Vec<[f64; 4]> {
            let seen: std::collections::HashSet<&Key<'a>> = other.iter().map(|(k, _)| k).collect();
            mine.iter().filter(|(k, _)| !seen.contains(k)).map(|(_, r)| *r).collect()
        }
        // The annotations of each file that the other lacks, each in its own page's space.
        let mut changed: HashMap<(usize, usize), [Vec<[f64; 4]>; 2]> = HashMap::new();
        let regions = regions
            .map(|(old_page, page, rect, old_rect)| {
                let [olds, news] = changed.entry((old_page, page)).or_insert_with(|| {
                    let (olds, news) = (keyed(a, old_page), keyed(b, page));
                    [unmatched(&olds, &news), unmatched(&news, &olds)]
                });
                let touches = |rects: &[[f64; 4]], rect: [f64; 4]| {
                    rects.iter().any(|r| {
                        r[0].min(r[2]) - 1.0 <= rect[2]
                            && r[0].max(r[2]) + 1.0 >= rect[0]
                            && r[1].min(r[3]) - 1.0 <= rect[3]
                            && r[1].max(r[3]) + 1.0 >= rect[1]
                    })
                };
                let hit = touches(olds, old_rect) || touches(news, rect);
                VisualRegion { old_page, page, rect, old_rect, cause: if hit { VisualCause::Annotation } else { VisualCause::Other } }
            })
            .collect();
        Ok((regions, similarity))
    }

    /// The compare report as a new PDF (not opened).
    pub fn compare_report(&self, old: DocId, new: DocId) -> Result<Arc<Vec<u8>>, EditError> {
        self.compare_report_of(old, new, &[])
    }

    /// [`Session::compare_report`] of the changes on `pages` ([`Session::compare_pages`]).
    pub fn compare_report_of(&self, old: DocId, new: DocId, pages: &[usize]) -> Result<Arc<Vec<u8>>, EditError> {
        let c = self.compare_pages(old, new, pages)?;
        self.compare_report_for(&c, old, new, ((None, None), false), ChangeKinds::all(), WordOptions::default())
    }

    /// [`Session::compare_report`] of [`Session::compare_in`]: only the pages in each range. The
    /// report names each range beside its file, and every change lists the old and the new
    /// document's own page numbers.
    pub fn compare_report_in(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        self.compare_report_in_kinds(old, new, old_range, new_range, ChangeKinds::all())
    }

    /// [`Session::compare_report_in`] listing only the kinds of change in `kinds`. A report of a
    /// filter says which kinds it shows and how many changes it hid, counts the visual
    /// differences when `kinds.visual` is on (they are never listed), and says that images,
    /// annotations, formatting and background changes are not told apart from them.
    pub fn compare_report_in_kinds(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        kinds: ChangeKinds,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        self.compare_report_in_options(old, new, old_range, new_range, kinds, WordOptions::default())
    }

    /// [`Session::compare_report_in_kinds`] of a comparison that leaves out the word differences
    /// `options` names (case, sentence punctuation). The report says which were ignored.
    pub fn compare_report_in_options(
        &self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        kinds: ChangeKinds,
        options: WordOptions,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        self.compare_report_in_scans(old, new, (old_range, new_range), kinds, options, &ScanText::default())
    }

    /// [`Session::compare_report_in_options`] that also reads the text recognized on scanned
    /// pages; the report says that it did.
    pub fn compare_report_in_scans(
        &self,
        old: DocId,
        new: DocId,
        (old_range, new_range): (Option<PageRange>, Option<PageRange>),
        kinds: ChangeKinds,
        options: WordOptions,
        scans: &ScanText,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        if kinds.is_empty() {
            return Err(ChangeKinds::empty_error());
        }
        let c = self.compare_in_scans(old, new, old_range, new_range, options, scans)?;
        self.compare_report_for(&c, old, new, ((old_range, new_range), !scans.is_empty()), kinds, options)
    }

    fn compare_report_for(
        &self,
        c: &Comparison,
        old: DocId,
        new: DocId,
        ((old_range, new_range), recognized): ((Option<PageRange>, Option<PageRange>), bool),
        kinds: ChangeKinds,
        options: WordOptions,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        let name = |id, range: Option<PageRange>| {
            let n = self.get(id).map(|d| d.name.clone()).unwrap_or_default();
            match range {
                Some(r) if r.from == r.to => format!("{n} (page {})", r.from),
                Some(r) => format!("{n} (pages {} to {})", r.from, r.to),
                None => n,
            }
        };
        let mut notes = Vec::new();
        if recognized {
            notes.push("Text on scanned pages was read by text recognition, which can misread: check each difference against the pages.".to_string());
        }
        if options != WordOptions::default() {
            let mut ignored = Vec::new();
            if options.ignore_case {
                ignored.push("letter case");
            }
            if options.ignore_punctuation {
                ignored.push("sentence punctuation");
            }
            notes.push(format!("Ignored in the text comparison: {}.", ignored.join(", ")));
        }
        let shown = if kinds.is_all() { c.clone() } else { kinds.filter(c.clone()) };
        if !kinds.is_all() {
            notes.push(format!("Kinds of change shown: {}.", kinds.names().join(", ")));
            let hidden: Vec<String> = [Kind::Replaced, Kind::Inserted, Kind::Deleted]
                .into_iter()
                .filter(|k| !kinds.wants(*k) && c.count(*k) > 0)
                .map(|k| format!("{} {}", c.count(k), k.label().to_lowercase()))
                .collect();
            if !hidden.is_empty() {
                notes.push(format!("Hidden by the filter: {}.", hidden.join(", ")));
            }
            if kinds.visual {
                // A page that fails to render is left out of the count, as the panel does.
                let n = self.compare_visual_in(old, new, 72.0, old_range, new_range).unwrap_or_default().len();
                notes.push(format!("Visual differences (counted here, shaded in the viewer, never listed): {n}."));
            }
            notes.push(
                "Images, annotations, formatting and background or header/footer changes are not told apart: the comparison finds text changes and pixel differences only, so all of them count as visual."
                    .to_string(),
            );
        }
        let text = pdfcraft_compare::report_with_notes(&shown, &name(old, old_range), &name(new, new_range), &notes, c.identical());
        self.create_report("Compare Report", &text)
    }

    /// Mark the differences in `new` as comments: highlights over replaced and inserted text
    /// (blue, green) and a note where text was deleted (red), authored "Compare". One undoable
    /// step; returns how many comments were added.
    pub fn mark_differences(&mut self, old: DocId, new: DocId) -> Result<usize, EditError> {
        self.mark_differences_of(old, new, &[])
    }

    /// [`Session::mark_differences`] of the changes on `pages` ([`Session::compare_pages`]).
    pub fn mark_differences_of(&mut self, old: DocId, new: DocId, pages: &[usize]) -> Result<usize, EditError> {
        let c = self.compare_pages(old, new, pages)?;
        self.mark_comparison(old, new, &c, (pages, pages), &ScanText::default())
    }

    /// [`Session::mark_differences`] of [`Session::compare_in`]: only the changes between the
    /// pages in each range, placed on the newer document's own pages.
    pub fn mark_differences_in(
        &mut self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
    ) -> Result<usize, EditError> {
        self.mark_differences_in_kinds(old, new, old_range, new_range, ChangeKinds::all())
    }

    /// [`Session::mark_differences_in`] of the kinds of text change in `kinds`. Visual
    /// differences are never marked (they are regions, with no text to quote), so `kinds.visual`
    /// adds nothing here; a filter of only `visual` marks nothing.
    pub fn mark_differences_in_kinds(
        &mut self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        kinds: ChangeKinds,
    ) -> Result<usize, EditError> {
        self.mark_differences_in_options(old, new, old_range, new_range, kinds, WordOptions::default())
    }

    /// [`Session::mark_differences_in_kinds`] of a comparison that leaves out the word
    /// differences `options` names (case, sentence punctuation).
    pub fn mark_differences_in_options(
        &mut self,
        old: DocId,
        new: DocId,
        old_range: Option<PageRange>,
        new_range: Option<PageRange>,
        kinds: ChangeKinds,
        options: WordOptions,
    ) -> Result<usize, EditError> {
        self.mark_differences_in_scans(old, new, (old_range, new_range), kinds, options, &ScanText::default())
    }

    /// [`Session::mark_differences_in_options`] that also reads the text recognized on scanned
    /// pages.
    pub fn mark_differences_in_scans(
        &mut self,
        old: DocId,
        new: DocId,
        (old_range, new_range): (Option<PageRange>, Option<PageRange>),
        kinds: ChangeKinds,
        options: WordOptions,
        scans: &ScanText,
    ) -> Result<usize, EditError> {
        if kinds.is_empty() {
            return Err(ChangeKinds::empty_error());
        }
        let (old_sel, new_sel) = self.range_pages(old, new, old_range, new_range)?;
        let c = kinds.filter(self.compare_selected(old, new, (&old_sel, &new_sel), options, scans)?);
        self.mark_comparison(old, new, &c, (&old_sel, &new_sel), scans)
    }

    /// The comments for the changes `c` of the selected pages of each document.
    fn mark_comparison(
        &mut self,
        old: DocId,
        new: DocId,
        c: &Comparison,
        (old_sel, new_sel): (&[usize], &[usize]),
        scans: &ScanText,
    ) -> Result<usize, EditError> {
        let old_words = compared_words(self.get(old).ok_or(EditError::NoDocument)?, old_sel, &scans.old);
        let new_words = compared_words(self.get(new).ok_or(EditError::NoDocument)?, new_sel, &scans.new);
        let new_page_crops: Vec<Option<[f64; 4]>> =
            self.get(new).map(|d| d.info.pages.iter().map(|info| Some(info.crop.map(f64::from))).collect()).unwrap_or_default();
        let new_pages = new_page_crops.len();
        // `compare` groups consecutive edits into one `Change`, and a change's new-side
        // words are a contiguous run of `new_words` with unchanged words between changes.
        // Track where the next run may start instead of counting only changed words, so
        // unchanged words before a change are not mistaken for its words.
        let mut new_search_from = 0usize;
        let mut old_search_from = 0usize;
        let mut edits = Vec::new();
        for ch in &c.changes {
            let color = colour(ch.kind);
            let contents = match ch.kind {
                Kind::Replaced => format!("Replaced: \"{}\" with \"{}\"", ch.old.text, ch.new.text),
                Kind::Inserted => format!("Inserted: \"{}\"", ch.new.text),
                Kind::Deleted => format!("Deleted: \"{}\"", ch.old.text),
            };
            // `compare` groups consecutive edits into one `Change`, and a change's new-side
            // words are a contiguous run of `new_words` with unchanged words between changes:
            // search on from the previous change's end first, then from the start.
            let new_slice = match find_run(&new_words, &ch.new.text, new_search_from, ch.new.page, &ch.new.rects, ch.new.near)
                .or_else(|| find_run(&new_words, &ch.new.text, 0, ch.new.page, &ch.new.rects, ch.new.near))
            {
                Some(start) => {
                    let count = ch.new.text.split_whitespace().count();
                    new_search_from = (start + count).min(new_words.len());
                    &new_words[start..start + count]
                }
                // The change's words aren't in the document as words (spacing, ligatures): the
                // rectangles the diff found are used as they are.
                None => &new_words[0..0],
            };

            let old_word_count = ch.old.text.split_whitespace().count();
            let mut old_slice = None;
            if old_word_count > 0 && old_word_count <= old_words.len() {
                let found = find_run(&old_words, &ch.old.text, old_search_from, ch.old.page, &ch.old.rects, ch.old.near)
                    .or_else(|| find_run(&old_words, &ch.old.text, 0, ch.old.page, &ch.old.rects, ch.old.near));
                if let Some(start) = found {
                    old_search_from = (start + old_word_count).min(old_words.len());
                    if ch.kind == Kind::Deleted {
                        old_slice = Some(&old_words[start..start + old_word_count]);
                    }
                }
            }

            // With different pages selected in each file, an old page number says nothing about
            // the newer document: the note goes where the comparison placed the change (below).
            if ch.kind == Kind::Deleted && old_sel == new_sel {
                if let Some(slice) = old_slice {
                    let mut pages_in_order: Vec<usize> = Vec::new();
                    for w in slice {
                        if !pages_in_order.contains(&w.page) {
                            pages_in_order.push(w.page);
                        }
                    }
                    for page in pages_in_order {
                        let first_rect = slice.iter().filter(|w| w.page == page).map(|w| w.rect).next();
                        let target_page = if page < new_pages { page } else { new_pages.saturating_sub(1) };
                        let near = if page == target_page { first_rect } else { None };
                        let near = near.or_else(|| new_page_crops.get(target_page).copied().flatten());
                        let Some(r) = near else { continue };
                        let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                        let mut style = crate::Style::default_for(&shape);
                        style.color = color;
                        edits.push(Edit::AddAnnotation(NewAnnotation {
                            page: target_page,
                            shape,
                            style,
                            contents: contents.clone(),
                            author: "Compare".into(),
                        }));
                    }
                    continue;
                }

                let mut pages_in_order: Vec<usize> =
                    if ch.old.page <= ch.old.last_page { (ch.old.page..=ch.old.last_page).collect() } else { vec![ch.old.page] };
                pages_in_order.retain(|p| old_sel.is_empty() || old_sel.contains(p));
                pages_in_order.sort();
                pages_in_order.dedup();
                if pages_in_order.is_empty() {
                    pages_in_order.push(ch.old.page);
                }
                for page in pages_in_order {
                    let target_page = if page < new_pages { page } else { new_pages.saturating_sub(1) };
                    let first_rect = if page == target_page { new_words.iter().find(|w| w.page == target_page).map(|w| w.rect) } else { None };
                    let near = first_rect.or_else(|| new_page_crops.get(target_page).copied().flatten());
                    let Some(r) = near else { continue };
                    let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                    let mut style = crate::Style::default_for(&shape);
                    style.color = color;
                    edits.push(Edit::AddAnnotation(NewAnnotation {
                        page: target_page,
                        shape,
                        style,
                        contents: contents.clone(),
                        author: "Compare".into(),
                    }));
                }
                continue;
            }
            if ch.new.rects.is_empty() {
                let Some(r) = ch.new.near else { continue };
                let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                let mut style = crate::Style::default_for(&shape);
                style.color = color;
                edits.push(Edit::AddAnnotation(NewAnnotation { page: ch.new.page, shape, style, contents, author: "Compare".into() }));
                continue;
            }
            // A change can span several pages, and its rectangles keep their own pages. Re-derive
            // the rectangles from the change's words so later-page rectangles are not attached to
            // the first page or lost.
            let (rects, rect_pages) = rects_for_words(new_slice);
            let (rects, rect_pages) =
                if rects.is_empty() { (ch.new.rects.clone(), vec![ch.new.page; ch.new.rects.len()]) } else { (rects, rect_pages) };
            let mut pages_in_order: Vec<usize> = Vec::new();
            for page in &rect_pages {
                if !pages_in_order.contains(page) {
                    pages_in_order.push(*page);
                }
            }
            for page in pages_in_order {
                let rects: Vec<[f64; 4]> = rects.iter().zip(&rect_pages).filter(|(_, p)| **p == page).map(|(r, _)| *r).collect();
                let shape = Shape::TextMarkup {
                    kind: Markup::Highlight,
                    quads: rects.iter().map(|r| [r[0], r[3], r[2], r[3], r[0], r[1], r[2], r[1]]).collect(),
                };
                let mut style = crate::Style::default_for(&shape);
                style.color = color;
                edits.push(Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: contents.clone(), author: "Compare".into() }));
            }
        }
        let n = edits.len();
        if n > 0 {
            self.apply(new, Edit::Batch { label: "Mark differences".into(), edits })?;
        }
        Ok(n)
    }
}

/// How an Excel export lays the document out on sheets.
pub use pdfcraft_export::XlsxSheets;

/// Export a PDF ▸ Word, Excel, PowerPoint, HTML or RTF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeFormat {
    Docx,
    Xlsx,
    Pptx,
    Html,
    /// CSS-free HTML that preserves text and inline images but drops colours and layout styling.
    HtmlSimple,
    Rtf,
    Markdown,
    /// Pages, headings, paragraphs and tables as XML; pictures and layout are left out.
    Xml,
}

impl OfficeFormat {
    pub fn extension(self) -> &'static str {
        match self {
            OfficeFormat::Docx => "docx",
            OfficeFormat::Xlsx => "xlsx",
            OfficeFormat::Pptx => "pptx",
            OfficeFormat::Html => "html",
            OfficeFormat::HtmlSimple => "html",
            OfficeFormat::Rtf => "rtf",
            OfficeFormat::Markdown => "md",
            OfficeFormat::Xml => "xml",
        }
    }

    pub fn from_extension(ext: &str) -> Option<OfficeFormat> {
        match ext.to_ascii_lowercase().as_str() {
            "docx" => Some(OfficeFormat::Docx),
            "xlsx" => Some(OfficeFormat::Xlsx),
            "pptx" => Some(OfficeFormat::Pptx),
            "html" | "htm" => Some(OfficeFormat::Html),
            "rtf" => Some(OfficeFormat::Rtf),
            "md" | "markdown" => Some(OfficeFormat::Markdown),
            "xml" => Some(OfficeFormat::Xml),
            _ => None,
        }
    }
}

/// A Word, Excel, PowerPoint, HTML, RTF or Markdown export ([`crate::Document::export_office_checked`],
/// [`crate::Document::export_xlsx_checked`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfficeExport {
    /// The exported file.
    pub bytes: Vec<u8>,
    /// Pages (0-based) that draw forms nested deeper than [`MAX_FORM_DEPTH`] or more of them
    /// than [`MAX_FORM_VISITS`], or pictures past [`MAX_EXPORT_IMAGE_BYTES`] or past what one export
    /// may decode: export stops reading there to stay bounded on hostile files, so the text and images of those forms, or
    /// those pictures, are missing from `bytes`. RTF also lists the pages that lost a picture to
    /// its own limits (it repeats a picture's data at every placement) or one whose rotation it
    /// couldn't bake in; their other content is kept. A picture no format can encode (a JPX image,
    /// say) is left out of every format without being listed.
    pub truncated_pages: Vec<usize>,
}

/// An image object prepared for Office export: its file extension and encoded bytes, or why it is
/// left out (`Err(true)`: past [`MAX_EXPORT_IMAGE_BYTES`], or what the export may decode;
/// `Err(false)`: it can't be encoded).
type PreparedImage = Result<(&'static str, Arc<[u8]>), bool>;

/// Displayed points per user-space unit on `info`'s page (`/UserUnit`), 1 when the page has no
/// usable size.
pub(crate) fn display_unit(info: &pdfcraft_render::PageInfo) -> f64 {
    let crop_width = f64::from(info.crop[2] - info.crop[0]);
    let display_width = f64::from(if info.rotation.is_multiple_of(180) { info.width } else { info.height });
    if crop_width > 0.0 && crop_width.is_finite() && display_width.is_finite() { display_width / crop_width } else { 1.0 }
}

/// Whether a font's name says it is monospaced (`CourierNewPSMT`, `DejaVuSansMono`).
pub(crate) fn monospaced(base_font: &str) -> bool {
    // A subset's name starts with a random tag and a plus sign.
    let f = base_font.split_once('+').map_or(base_font, |(_, name)| name).to_ascii_lowercase();
    ["courier", "consolas", "menlo", "monaco", "inconsolata", "typewriter"].iter().any(|n| f.contains(n))
        || f.replace("monotype", "").contains("mono")
}

/// Bold and italic as a font's name says them (`Arial-BoldItalicMT`).
pub(crate) fn weight_and_slant(base_font: &str) -> (bool, bool) {
    let f = base_font.to_ascii_lowercase();
    (f.contains("bold") || f.contains("black") || f.contains("heavy"), f.contains("italic") || f.contains("oblique"))
}

impl crate::Document {
    /// The pages as paragraphs and images (for Word, HTML and RTF export), including what
    /// form XObjects draw.
    pub fn export_pages(&self) -> Vec<pdfcraft_export::Page> {
        self.export_pages_checked(true, MAX_EXPORT_IMAGE_BYTES).0
    }

    /// [`Self::export_pages`], and the pages whose forms were left partly unread or whose
    /// pictures went past `image_budget` bytes ([`OfficeExport::truncated_pages`]). Without
    /// `images` no picture is prepared.
    pub(crate) fn export_pages_checked(&self, images: bool, image_budget: usize) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let Some(editor) = self.editor.as_ref() else { return (Vec::new(), Vec::new()) };
        self.export_pages_within(images, image_budget, &mut pdfcraft_cos::ImageBudget::new(&editor.cos))
    }

    /// [`Self::export_pages_checked`] for the pages in `only` (0-based; all when `None`), in document
    /// order: a page not chosen is not read at all. The truncated pages keep their document index.
    pub(crate) fn export_selected_pages_checked(
        &self,
        images: bool,
        image_budget: usize,
        only: Option<&[usize]>,
    ) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let Some(editor) = self.editor.as_ref() else { return (Vec::new(), Vec::new()) };
        self.export_selected_pages_within(images, image_budget, &mut pdfcraft_cos::ImageBudget::new(&editor.cos), only)
    }

    /// [`Self::export_pages_checked`], its pictures decoded within `image_work`, which is shared
    /// by the whole export: a picture past it is left out like one past `image_budget`.
    pub(crate) fn export_pages_within(
        &self,
        images: bool,
        image_budget: usize,
        image_work: &mut pdfcraft_cos::ImageBudget,
    ) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        self.export_selected_pages_within(images, image_budget, image_work, None)
    }

    /// [`Self::export_pages_within`] for the pages in `only` (see [`Self::export_selected_pages_checked`]).
    pub(crate) fn export_selected_pages_within(
        &self,
        images: bool,
        image_budget: usize,
        image_work: &mut pdfcraft_cos::ImageBudget,
        only: Option<&[usize]>,
    ) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return (Vec::new(), Vec::new()) };
        self.export_pages_from(cos, images, image_budget, image_work, only)
    }

    /// [`Self::export_pages_within`] reading `cos`: the document's own objects, or a copy of them
    /// with recognized words added.
    fn export_pages_from(
        &self,
        cos: &pdfcraft_cos::Document,
        images: bool,
        image_budget: usize,
        image_work: &mut pdfcraft_cos::ImageBudget,
        only: Option<&[usize]>,
    ) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let mut truncated = Vec::new();
        // Each image object is encoded once and shared by every place that draws it.
        let mut encoded: HashMap<ObjRef, PreparedImage> = HashMap::new();
        let mut masks = pdfcraft_create::Masks::default();
        let mut image_bytes = image_budget;
        let pages = self
            .info
            .pages
            .iter()
            .enumerate()
            .filter(|(i, _)| only.is_none_or(|keep| keep.contains(i)))
            .map(|(i, info)| {
                // Export uses the visible page in points, y up. Raw PDF coordinates include
                // CropBox offsets and precede /Rotate and /UserUnit.
                let visible_rect = |r: [f64; 4]| {
                    let a = info.user_to_view(r[0] as f32, r[1] as f32);
                    let b = info.user_to_view(r[2] as f32, r[3] as f32);
                    [a[0].min(b[0]) as f64, (info.height - a[1].max(b[1])) as f64, a[0].max(b[0]) as f64, (info.height - a[1].min(b[1])) as f64]
                };
                let unit = display_unit(info);
                let reading = pdfcraft_edit::reading_blocks_checked(cos, i).unwrap_or_default();
                let forms_unread = reading.truncated;
                let blocks = reading
                    .blocks
                    .into_iter()
                    .filter(|b| !b.text.trim().is_empty())
                    .map(|b| {
                        let (bold, italic) = weight_and_slant(&b.base_font);
                        // `text` is trimmed; the editor text keeps the source's own spaces.
                        let space_around = [b.editor_text.starts_with(char::is_whitespace), b.editor_text.ends_with(char::is_whitespace)];
                        pdfcraft_export::Block {
                            space_around,
                            mono: monospaced(&b.base_font),
                            text: b.text,
                            rect: visible_rect(b.rect),
                            size: b.size * unit,
                            bold,
                            // Or as reading tells it: by the face's name or italic angle, or letters its matrix leans.
                            italic: b.italic || italic,
                            color: b.color,
                            rotation: b.rotation - f64::from(info.rotation),
                        }
                    })
                    .collect();
                let placed = if images { pdfcraft_edit::reading_images(cos, i).unwrap_or_default() } else { Vec::new() };
                let mut over_budget = false;
                let images = placed
                    .iter()
                    .filter_map(|im| {
                        let object = im.object?;
                        let prepared = encoded.entry(object).or_insert_with(|| {
                            let refused = image_work.refused();
                            let (ext, bytes) = pdfcraft_create::image_file_reusing(cos, object, &mut *image_work, &mut masks)
                                .map_err(|_| image_work.refused() > refused)?;
                            image_bytes = image_bytes.checked_sub(bytes.len()).ok_or(true)?;
                            Ok((if ext == "jpg" { "jpg" } else { "png" }, Arc::from(bytes)))
                        });
                        over_budget |= matches!(prepared, Err(true));
                        let (ext, bytes) = prepared.clone().ok()?;
                        Some(pdfcraft_export::Image {
                            ext,
                            bytes,
                            rect: visible_rect(im.rect),
                            size: [im.matrix[0].hypot(im.matrix[1]) * unit, im.matrix[2].hypot(im.matrix[3]) * unit],
                            rotation: im.matrix[1].atan2(im.matrix[0]).to_degrees() - f64::from(info.rotation),
                        })
                    })
                    .collect();
                if forms_unread || over_budget {
                    truncated.push(i);
                }
                // The page colour (Edit a PDF ▸ Background, a producer's page fill) for formats that keep one.
                let background = pdfcraft_edit::page_background(cos, i).ok().flatten();
                // The ruled lines tell a drawn table from text that merely lines up (#5149).
                let rules = pdfcraft_edit::page_rules(cos, i).unwrap_or_default().into_iter().map(visible_rect).collect();
                pdfcraft_export::Page { width: info.width as f64, height: info.height as f64, blocks, images, background, rules }
            })
            .collect();
        (pages, truncated)
    }

    /// The document as a Word, PowerPoint, HTML or RTF file.
    pub fn export_office(&self, format: OfficeFormat) -> Vec<u8> {
        self.export_office_checked(format).bytes
    }

    /// [`Self::export_office`], and the pages whose text it had to leave out
    /// ([`OfficeExport::truncated_pages`]).
    pub fn export_office_checked(&self, format: OfficeFormat) -> OfficeExport {
        // Excel, Markdown and XML leave pictures out.
        let (pages, truncated_pages) =
            self.export_pages_checked(!matches!(format, OfficeFormat::Xlsx | OfficeFormat::Markdown | OfficeFormat::Xml), MAX_EXPORT_IMAGE_BYTES);
        self.office_file(format, pages, truncated_pages)
    }

    /// [`Self::export_office_checked`] with the words `found` on scanned pages (what
    /// [`Session::scan_ocr_job`](crate::Session::scan_ocr_job) read) added first, so they are
    /// exported too. They are added to a copy: the document does not change.
    pub fn export_office_with_ocr(&self, format: OfficeFormat, found: &[crate::ocr::OcrPage]) -> Result<OfficeExport, String> {
        let cos = self.with_words(found)?;
        let images = !matches!(format, OfficeFormat::Xlsx | OfficeFormat::Markdown | OfficeFormat::Xml);
        let mut work = pdfcraft_cos::ImageBudget::new(&cos);
        let (pages, truncated_pages) = self.export_pages_from(&cos, images, MAX_EXPORT_IMAGE_BYTES, &mut work, None);
        Ok(self.office_file(format, pages, truncated_pages))
    }

    /// A copy of the document's objects with the words `found` added to their pages.
    fn with_words(&self, found: &[crate::ocr::OcrPage]) -> Result<pdfcraft_cos::Document, String> {
        let mut cos = self.editor.as_ref().ok_or("this document can't be read for export")?.cos.clone();
        for page in found.iter().filter(|p| !p.words.is_empty()) {
            crate::ocr::layer::add_text(&mut cos, page.page, &crate::export::lines(&page.words)).map_err(|e| e.to_string())?;
        }
        Ok(cos)
    }

    /// Each page's tables, placed on the displayed page in points from the top left.
    pub(crate) fn table_places(&self, cos: &pdfcraft_cos::Document) -> Vec<crate::export::PageTable> {
        let mut work = pdfcraft_cos::ImageBudget::new(cos);
        let (pages, _) = self.export_pages_from(cos, false, 0, &mut work, None);
        let mut out = Vec::new();
        for (i, page) in pages.iter().enumerate() {
            for ([x0, y0, x1, y1], text) in pdfcraft_export::table_texts(page) {
                let rect = [x0 as f32, (page.height - y1) as f32, x1 as f32, (page.height - y0) as f32];
                out.push(crate::export::PageTable { page: i, rect, text });
            }
        }
        out
    }

    /// Mark the words under each web or email link of `pages` (all the document's pages, in
    /// order), so the writers make them links.
    fn mark_links(&self, pages: &mut [pdfcraft_export::Page]) {
        for block in pages.iter_mut().flat_map(|p| p.blocks.iter_mut()) {
            block.text = pdfcraft_export::unmarked(&block.text);
        }
        let links = self.web_links();
        if links.is_empty() {
            return;
        }
        let mut text = crate::export::Exporter::from_source(self.export_source());
        let mut read = HashMap::new();
        for link in links {
            let (Some(page), Some(info)) = (pages.get_mut(link.page), self.info.pages.get(link.page)) else { continue };
            let Some(on) = read.entry(link.page).or_insert_with(|| text.page_text(link.page)) else { continue };
            // A link over several lines marks each line's words.
            for (words, rect) in link.words(on) {
                // Export measures up from the foot of the page.
                let (middle, x0) = (f64::from(info.height) - f64::from(rect[1] + rect[3]) / 2.0, f64::from(rect[0]));
                let x1 = f64::from(rect[2]);
                let under = |b: &pdfcraft_export::Block| b.rect[1] <= middle && middle <= b.rect[3] && b.rect[0] < x1 && b.rect[2] > x0;
                for block in page.blocks.iter_mut().filter(|b| under(b)) {
                    let at = (x0 - block.rect[0]) / (block.rect[2] - block.rect[0]).max(1.0);
                    if let Some(marked) = pdfcraft_export::mark_link(&block.text, &words, at.clamp(0.0, 1.0), &link.url) {
                        block.text = marked;
                        break;
                    }
                }
            }
        }
    }

    /// `pages` written in `format`.
    fn office_file(&self, format: OfficeFormat, mut pages: Vec<pdfcraft_export::Page>, mut truncated_pages: Vec<usize>) -> OfficeExport {
        self.mark_links(&mut pages);
        let title = self.info.title.clone().unwrap_or_else(|| self.name.trim_end_matches(".pdf").to_string());
        // Word and HTML name the document's language (`/Lang`), so spelling is checked in it;
        // Excel reads its numbers by it (`1.234`: a thousand and more, or just over one).
        let language = self.initial_view().language;
        let bytes = match format {
            OfficeFormat::Docx => pdfcraft_export::docx_with_language(&pages, &title, language.as_deref()),
            OfficeFormat::Xlsx => pdfcraft_export::xlsx_with_language(&pages, &title, XlsxSheets::default(), language.as_deref()),
            OfficeFormat::Pptx => pdfcraft_export::pptx(&pages, &title),
            OfficeFormat::Html => pdfcraft_export::html_with_language(&pages, &title, language.as_deref()).into_bytes(),
            OfficeFormat::HtmlSimple => pdfcraft_export::html_simple_with_language(&pages, &title, language.as_deref()).into_bytes(),
            OfficeFormat::Rtf => {
                let (rtf, omitted) = pdfcraft_export::rtf_with_title_checked(&pages, &title);
                truncated_pages.extend(omitted);
                truncated_pages.sort_unstable();
                truncated_pages.dedup();
                rtf.into_bytes()
            }
            OfficeFormat::Markdown => pdfcraft_export::markdown(&pages).into_bytes(),
            OfficeFormat::Xml => pdfcraft_export::xml(&pages, &title, language.as_deref()).into_bytes(),
        };
        OfficeExport { bytes, truncated_pages }
    }

    /// [`Self::export_xlsx_checked`] with the words `found` on scanned pages added to a copy
    /// first, so they are exported too.
    pub fn export_xlsx_with_ocr(&self, sheets: XlsxSheets, pages: Option<&[usize]>, found: &[crate::ocr::OcrPage]) -> Result<OfficeExport, String> {
        let cos = self.with_words(found)?;
        let mut work = pdfcraft_cos::ImageBudget::new(&cos);
        let (read, truncated_pages) = self.export_pages_from(&cos, false, 0, &mut work, pages);
        let title = self.info.title.clone().unwrap_or_else(|| self.name.trim_end_matches(".pdf").to_string());
        let language = self.initial_view().language;
        Ok(OfficeExport { bytes: pdfcraft_export::xlsx_with_language(&read, &title, sheets, language.as_deref()), truncated_pages })
    }

    /// Export a PDF ▸ Excel with the sheets chosen: the whole document on one sheet, or a sheet
    /// per page; `pages` (0-based) limits it to some pages, in document order.
    pub fn export_xlsx(&self, sheets: XlsxSheets, pages: Option<&[usize]>) -> Vec<u8> {
        self.export_xlsx_checked(sheets, pages).bytes
    }

    /// [`Self::export_xlsx`], and the pages among those exported whose text it had to leave out
    /// ([`OfficeExport::truncated_pages`]).
    pub fn export_xlsx_checked(&self, sheets: XlsxSheets, pages: Option<&[usize]>) -> OfficeExport {
        // Excel leaves pictures out, so none is prepared.
        // Only the chosen pages are read.
        let (all, truncated_pages) = self.export_selected_pages_checked(false, 0, pages);
        let title = self.info.title.clone().unwrap_or_else(|| self.name.trim_end_matches(".pdf").to_string());
        // Numbers are read in the document's language (`/Lang`).
        let language = self.initial_view().language;
        OfficeExport { bytes: pdfcraft_export::xlsx_with_language(&all, &title, sheets, language.as_deref()), truncated_pages }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_differences_marks_each_occurrence() {
        let build = |second: &str| -> Vec<u8> {
            let first_text = "Rate 950";
            let second_text = second;
            let c1 = format!("BT /F1 12 Tf 100 700 Td ({first_text}) Tj ET");
            let c2 = format!("BT /F1 12 Tf 100 700 Td ({second_text}) Tj ET");
            let o1 = "<< /Type /Catalog /Pages 2 0 R >>".to_string();
            let o2 = "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string();
            let o3 = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>".to_string();
            let o4 = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 7 0 R >>".to_string();
            let o5 = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string();
            let o6 = format!("<< /Length {} >>\nstream\n{}\nendstream", c1.len(), c1);
            let o7 = format!("<< /Length {} >>\nstream\n{}\nendstream", c2.len(), c2);
            let objects = [o1, o2, o3, o4, o5, o6, o7];
            let mut pdf = String::new();
            pdf.push_str("%PDF-1.4\n");
            let mut offsets = Vec::new();
            for obj in &objects {
                offsets.push(pdf.len());
                pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", offsets.len(), obj));
            }
            let xref = pdf.len();
            pdf.push_str("xref\n0 8\n0000000000 65535 f \n");
            for off in offsets {
                pdf.push_str(&format!("{:010} 00000 n \n", off));
            }
            pdf.push_str(&format!("trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", xref));
            pdf.into_bytes()
        };

        let old_bytes = build("Rate 900");
        let new_bytes = build("Rate 950");

        let mut session = Session::new();
        let old = session.open("old.pdf", None, Arc::new(old_bytes), None).unwrap();
        let new = session.open("new.pdf", None, Arc::new(new_bytes), None).unwrap();

        let marked = session.mark_differences_of(old, new, &[]).unwrap();
        assert_eq!(marked, 1);

        let doc = session.get(new).unwrap();
        assert!((0..2).any(|i| doc.comment_props(1, i).is_some()));
        assert!((0..2).all(|i| doc.comment_props(0, i).is_none()));
    }
}
