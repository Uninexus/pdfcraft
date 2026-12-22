use std::io::Read as _;
use std::path::{Component, Path};

use super::{
    Arc, CombineSource, Combined, DataFormat, DocId, EditError, Hairlines, HairlinesFixed, Hidden, ImagePage, ImageResolution,
    LOW_RESOLUTION_PRINT_DPI, OptimizeReport, SaveOptions, Session, SourceKind, SplitPart, check_reopens, decode_text, guard, open_source,
    open_source_with, optimize, print, print_layer_states, print_raster, set_default_layer_state, source_kind, writable, write_full,
};
use crate::{OfficeLocator, OfficeRunner};

/// Why printer's marks were refused for a print that goes as pictures.
const MARKS_AS_PICTURES: &str = "printer marks print with the pages as they are, not as pictures: leave out as_image, black_only and app-managed colour (a document that allows only low-resolution printing always prints as pictures)";

/// Whether a conversion may run LibreOffice for an Office document (seconds, in another
/// process) or must refuse it because the caller is on the frame thread.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Office {
    Convert,
    Refuse,
}

/// The largest picture a Markdown file brings in.
const MAX_PICTURE_FILE: u64 = 20 * 1024 * 1024;

/// The bytes of the picture `path` names inside `folder`. The path comes from the document, so
/// only a relative one that stays in the folder (links resolved) is read.
fn local_picture(folder: &Path, path: &str) -> Option<Vec<u8>> {
    let relative = Path::new(path);
    if !relative.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    let root = folder.canonicalize().ok()?;
    let file = root.join(relative).canonicalize().ok()?;
    if !file.starts_with(&root) || !file.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_PICTURE_FILE) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file).ok()?.take(MAX_PICTURE_FILE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The most bytes of PDFs one converting insert holds at once.
const MAX_CONVERTED_BYTES: u64 = 512 * 1024 * 1024;

/// What became of Print's comment summary ([`Session::print_pdf_with_comment_summary`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentSummary {
    /// `pages` summary pages, covering `comments` comments, follow the document's sheets.
    Added { pages: usize, comments: usize },
    /// The printed pages have no comments: nothing was added.
    NoComments,
}

impl CommentSummary {
    /// Whether a summary page can join a print laid out as `settings` says: not a booklet, poster,
    /// label or selected-area print, whose sheets have no place for it, and not a print as image
    /// or a colour-managed one (pictures), whose pages the summary's text would not follow.
    pub fn check_layout(settings: &print::Settings) -> Result<(), EditError> {
        if matches!(settings.layout, print::Layout::Booklet { .. } | print::Layout::Poster { .. } | print::Layout::Label { .. })
            || settings.area.is_some()
        {
            return Err(EditError::Print(
                "a summary of the comments can't join a booklet, poster, label or selected-area print: print the summary on its own with Summarize Comments".into(),
            ));
        }
        if settings.raster.is_some() {
            return Err(EditError::Print(
                "a summary of the comments can't join a print as image, a print with colours as black or a colour-managed print, whose pages are pictures: turn that off, or print the summary on its own with Summarize Comments".into(),
            ));
        }
        Ok(())
    }
}

/// The name of the edit that inserts what the clipboard holds, one of [`crate::BATCH_LABELS`].
pub const INSERT_FROM_CLIPBOARD: &str = "Insert pages from the clipboard";

/// What [`Session::plan_insert`] made of a set of files.
#[derive(Debug)]
pub struct InsertPlan {
    /// The edit that inserts them all, or `None` when none could be used.
    pub edit: Option<crate::Edit>,
    /// The 0-based page the first inserted page takes.
    pub start: usize,
    /// How many pages the edit inserts.
    pub pages: usize,
    /// The sources left out, each with its name and why.
    pub skipped: Vec<(String, String)>,
}

/// Why a source can't be used: the error's text without the file's name, which the entry holds.
fn source_problem(name: &str, error: &EditError) -> String {
    let mut why = error.to_string();
    while let Some(rest) = why.strip_prefix(name).and_then(|r| r.strip_prefix(": ")) {
        why = rest.to_string();
    }
    why
}

impl Session {
    /// Look for LibreOffice with `locator` instead of the usual places (`PDFCRAFT_SOFFICE`, the
    /// `PATH`, the install folders): a stand-in for it, in tests.
    pub fn with_office_locator(mut self, locator: OfficeLocator) -> Self {
        self.set_office_locator(locator);
        self
    }

    /// [`Self::with_office_locator`] on a session that is already open.
    pub fn set_office_locator(&mut self, locator: OfficeLocator) {
        self.office = OfficeRunner::with_locator(locator);
    }

    /// What converts Office documents for this session, for a worker thread to hold: Insert,
    /// Combine and Create ▸ Multiple files convert there, off the frame thread.
    pub fn office_runner(&self) -> OfficeRunner {
        self.office.clone()
    }

    /// The page count of another PDF (Replace Pages, Insert Pages dialogs).
    pub fn page_count_of(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<usize, EditError> {
        Ok(pdfcraft_organize::page_count(&open_source(name, bytes)?)?)
    }

    /// A new blank document (Create ▸ Blank page).
    pub fn create_blank(&self, width: f64, height: f64, pages: usize) -> Result<Arc<Vec<u8>>, EditError> {
        self.write_new(&pdfcraft_create::blank(width, height, pages)?)
    }

    /// A new document with one page per image (PNG, JPEG).
    pub fn create_from_images(&self, images: &[(String, Vec<u8>)]) -> Result<Arc<Vec<u8>>, EditError> {
        self.write_new(&pdfcraft_create::from_images(images)?)
    }

    /// Create image pages at embedded resolution or a fixed dpi, without resampling.
    pub fn create_from_images_with_resolution(&self, images: &[(String, Vec<u8>)], resolution: ImageResolution) -> Result<Arc<Vec<u8>>, EditError> {
        self.create_from_images_with(images, resolution, ImagePage::Image)
    }

    /// Create image pages at a resolution, each on its own size or on one fixed sheet (scaled to
    /// fit and centred). Pixels are never resampled either way.
    pub fn create_from_images_with(
        &self,
        images: &[(String, Vec<u8>)],
        resolution: ImageResolution,
        page: ImagePage,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        self.write_new(&pdfcraft_create::from_images_with(images, resolution, page)?)
    }

    /// A new document from plain text (US Letter, 11 pt Helvetica, or the bundled Inter face for
    /// text with Latin, Greek or Cyrillic letters Helvetica can't draw). Text neither can draw is
    /// refused, naming the line and the character (never set as `?`).
    pub fn create_from_text(&self, title: &str, text: &str) -> Result<Arc<Vec<u8>>, EditError> {
        self.write_new(&pdfcraft_create::from_text(title, text, pdfcraft_create::LETTER, 11.0)?)
    }

    /// A PDF laid out from Markdown (see [`pdfcraft_create::from_markdown`]).
    pub fn create_from_markdown(&self, title: &str, text: &str) -> Result<Arc<Vec<u8>>, EditError> {
        self.create_from_markdown_in(title, text, None)
    }

    /// [`Self::create_from_markdown`] for a file in `folder`: the PNG and JPEG pictures it names
    /// by a relative path inside that folder are embedded.
    pub fn create_from_markdown_in(&self, title: &str, text: &str, folder: Option<&Path>) -> Result<Arc<Vec<u8>>, EditError> {
        let mut supply = |path: &str| folder.and_then(|folder| local_picture(folder, path));
        self.write_new(&pdfcraft_create::from_markdown_with(title, text, pdfcraft_create::LETTER, &mut supply)?)
    }

    /// [`Self::convert_to_pdf`] for the file at `file`, so a Markdown file finds the pictures
    /// beside it ([`Self::create_from_markdown_in`]).
    pub fn convert_file_to_pdf(&self, name: &str, file: &Path, bytes: &Arc<Vec<u8>>) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        if source_kind(name, bytes) != Some(SourceKind::Markdown) {
            return self.convert_to_pdf(name, bytes);
        }
        let folder = file.parent().map(|p| if p.as_os_str().is_empty() { Path::new(".") } else { p });
        let title = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let created = guard(|| self.create_from_markdown_in(title, &decode_text(bytes), folder))
            .map_err(|_| EditError::Source(format!("{name}: the file could not be read")))?;
        Ok((SourceKind::Markdown, created?))
    }

    /// [`Self::convert_file_to_pdf`], putting an image source on `page`.
    pub fn convert_file_to_pdf_with(
        &self,
        name: &str,
        file: &Path,
        bytes: &Arc<Vec<u8>>,
        page: ImagePage,
    ) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        if source_kind(name, bytes) == Some(SourceKind::Markdown) {
            self.convert_file_to_pdf(name, file, bytes)
        } else {
            self.convert_to_pdf_with(name, bytes, page)
        }
    }

    /// The bytes to hand a flow that only takes a name and bytes (Insert pages, Combine) for the
    /// file at `file`: a Markdown file is made into a PDF here, while the folder holding its
    /// pictures is known. Anything else, and a Markdown file that can't be converted (the flow
    /// then says why), is returned as it is.
    pub fn with_markdown_pictures(&self, name: &str, file: &Path, bytes: Vec<u8>) -> Vec<u8> {
        if source_kind(name, &bytes) != Some(SourceKind::Markdown) {
            return bytes;
        }
        let bytes = Arc::new(bytes);
        let made = self.convert_file_to_pdf(name, file, &bytes).map(|(_, pdf)| pdf);
        Arc::unwrap_or_clone(made.unwrap_or(bytes))
    }

    /// [`Self::create_from_text`] for a report PdfCraft writes from documents (comment summaries,
    /// compare reports), which can quote any language: when the bundled Inter face can't draw it
    /// all, characters Helvetica can't draw are written as `[U+XXXX]`, and the report's first line
    /// says so, rather than the report being refused.
    pub(crate) fn create_report(&self, title: &str, text: &str) -> Result<Arc<Vec<u8>>, EditError> {
        let (doc, _escaped) = pdfcraft_create::from_text_escaped(title, text, pdfcraft_create::LETTER, 11.0)?;
        self.write_new(&doc)
    }

    /// Convert a file Create understands (an image, plain text or an Office document) to PDF
    /// bytes; a PDF is checked (it must open and allow copying pages) and returned as it is.
    /// An Office document runs LibreOffice ([`crate::office_to_pdf`]), which takes seconds: keep it off
    /// the frame thread ([`Self::convert_to_pdf_inline`] there).
    pub fn convert_to_pdf(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        self.convert(name, bytes, Office::Convert, ImagePage::Image)
    }

    /// [`Self::convert_to_pdf`], putting an image source on `page`. A PDF, text or Office source is
    /// unaffected: only an image is laid onto a sheet of a chosen size.
    pub fn convert_to_pdf_with(&self, name: &str, bytes: &Arc<Vec<u8>>, page: ImagePage) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        self.convert(name, bytes, Office::Convert, page)
    }

    /// [`Self::convert_to_pdf`] for a caller on the frame thread, which must not wait seconds for
    /// LibreOffice: an Office document is refused, pointing to File ▸ Open, which converts it in
    /// the background.
    pub fn convert_to_pdf_inline(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        self.convert(name, bytes, Office::Refuse, ImagePage::Image)
    }

    fn convert(&self, name: &str, bytes: &Arc<Vec<u8>>, office: Office, page: ImagePage) -> Result<(SourceKind, Arc<Vec<u8>>), EditError> {
        let Some(kind) = source_kind(name, bytes) else {
            return Err(EditError::Source(format!(
                "{name}: this file type can't be converted; use a PDF, an image, a .txt file or a Word, Excel or PowerPoint file"
            )));
        };
        if kind == SourceKind::Office && office == Office::Refuse {
            return Err(EditError::Source(format!(
                "{name}: Word, Excel and PowerPoint files can't be added here yet; open it with File ▸ Open, which converts it to a PDF"
            )));
        }
        let title = name.rsplit_once('.').map_or(name, |(s, _)| s);
        // Image decoders read untrusted bytes: a panic in one must not take the app down.
        let created = guard(|| match kind {
            SourceKind::Pdf => open_source(name, bytes).map(|_| bytes.clone()),
            SourceKind::Image => self.create_from_images_with(&[(name.to_string(), bytes.to_vec())], ImageResolution::Embedded, page),
            SourceKind::Text => self.create_from_text(title, &decode_text(bytes)),
            SourceKind::Markdown => self.create_from_markdown(title, &decode_text(bytes)),
            SourceKind::Office => self.office.convert(name, bytes),
        })
        .map_err(|_| EditError::Source(format!("{name}: the file could not be read")))?;
        Ok((kind, created?))
    }

    /// A file for Insert Pages into `dest`, as PDF bytes and its page count: an image, text or
    /// Office file is converted, and a PDF is checked as the insert itself checks it, so a file
    /// under `dest`'s own protection that withholds only page extraction is accepted, as pasted
    /// pages are (#5081). An Office document runs LibreOffice: keep it off the frame thread
    /// ([`Self::insert_source_inline`] there).
    pub fn insert_source(&self, dest: DocId, name: &str, bytes: &Arc<Vec<u8>>) -> Result<(usize, Arc<Vec<u8>>), EditError> {
        self.insert_source_with(dest, name, bytes, Office::Convert)
    }

    /// [`Self::insert_source`] on the frame thread: Office documents are refused, as
    /// [`Self::convert_to_pdf_inline`] refuses them. PDFs are still checked as the insert itself
    /// checks them (#5081).
    pub fn insert_source_inline(&self, dest: DocId, name: &str, bytes: &Arc<Vec<u8>>) -> Result<(usize, Arc<Vec<u8>>), EditError> {
        self.insert_source_with(dest, name, bytes, Office::Refuse)
    }

    fn insert_source_with(&self, dest: DocId, name: &str, bytes: &Arc<Vec<u8>>, office: Office) -> Result<(usize, Arc<Vec<u8>>), EditError> {
        if !matches!(source_kind(name, bytes), Some(SourceKind::Pdf)) {
            let (_, pdf) = self.convert(name, bytes, office, ImagePage::Image)?;
            return Ok((self.page_count_of(name, &pdf)?, pdf));
        }
        let src = crate::sources::open_source_into(name, bytes, self.cos(dest)?)?;
        Ok((pdfcraft_organize::page_count(&src)?, bytes.clone()))
    }

    /// Insert Pages from the clipboard (and any other set of files taken together): `sources`
    /// (a name and the bytes of each: PDFs, images and text files) as pages from position `at`
    /// of `dest`, in order, as the one edit [`InsertPlan::edit`], so they are one undo step and
    /// the pages land together (`at` is kept within the document). A source that can't be used,
    /// as a PDF, an image or a text file, is left out and named in [`InsertPlan::skipped`] with
    /// why; the edit is `None` when none could be. Office files are refused, as
    /// [`Self::insert_source_inline`] refuses them. Nothing is changed here: the caller applies
    /// the edit.
    pub fn plan_insert(&self, dest: DocId, at: usize, sources: impl IntoIterator<Item = (String, Arc<Vec<u8>>)>) -> InsertPlan {
        self.plan_insert_with(dest, at, sources, Office::Refuse, false)
    }

    /// [`Self::plan_insert`] for a caller that may wait: an Office document is converted with
    /// LibreOffice ([`OfficeRunner`]) like an image or a text file is, in the order given. It
    /// runs a separate process for seconds per document, so keep it off the frame thread. The
    /// first source that can't be used ends the plan: it is the only entry in
    /// [`InsertPlan::skipped`], later ones are not converted, and the caller decides whether to
    /// apply what came before. When any source is an Office document and LibreOffice can't be
    /// found, nothing is converted at all and that one error is the plan's only entry.
    pub fn plan_insert_converting(&self, dest: DocId, at: usize, sources: impl IntoIterator<Item = (String, Arc<Vec<u8>>)>) -> InsertPlan {
        self.plan_insert_with(dest, at, sources, Office::Convert, true)
    }

    fn plan_insert_with(
        &self,
        dest: DocId,
        at: usize,
        sources: impl IntoIterator<Item = (String, Arc<Vec<u8>>)>,
        office: Office,
        stop_at_first_skip: bool,
    ) -> InsertPlan {
        let count = self.get(dest).map_or(0, |d| d.info.pages.len());
        let start = at.min(count);
        let sources: Vec<(String, Arc<Vec<u8>>)> = sources.into_iter().collect();
        let (mut edits, mut pages, mut skipped) = (Vec::new(), 0usize, Vec::new());
        // Without LibreOffice nothing is worth converting: say so once, before any work.
        if office == Office::Convert
            && let Some((name, _)) = sources.iter().find(|(name, bytes)| source_kind(name, bytes) == Some(SourceKind::Office))
            && !self.office.is_available()
        {
            return InsertPlan {
                edit: None,
                start,
                pages,
                skipped: vec![(name.clone(), source_problem(name, &pdfcraft_create::libreoffice_missing(name).into()))],
            };
        }
        // What the sources hold once converted, against the cap the callers put on what they read.
        // (Each conversion is held to its own 120 s and 512 MB; a call with many documents can
        // still run for their sum, which callers bound by how many files they take.)
        let mut held = 0u64;
        for (name, bytes) in sources {
            let result = self.insert_source_with(dest, &name, &bytes, office).and_then(|(n, pdf)| {
                held = held.saturating_add(pdf.len() as u64);
                if office == Office::Convert && held > MAX_CONVERTED_BYTES {
                    return Err(EditError::Source(format!("{name}: the files total more than 512 MB once converted; insert fewer at a time")));
                }
                Ok((n, pdf))
            });
            match result {
                Ok((n, bytes)) => {
                    edits.push(crate::Edit::InsertPagesFrom {
                        name,
                        bytes,
                        pages: None,
                        at: start.saturating_add(pages),
                        field_conflicts: pdfcraft_organize::FieldConflicts::Rename,
                    });
                    pages = pages.saturating_add(n);
                }
                Err(e) => {
                    let why = source_problem(&name, &e);
                    skipped.push((name, why));
                    if stop_at_first_skip {
                        break;
                    }
                }
            }
        }
        let edit = (!edits.is_empty()).then(|| crate::Edit::Batch { label: INSERT_FROM_CLIPBOARD.into(), edits });
        InsertPlan { edit, start, pages, skipped }
    }

    /// The page count of a PDF for Replace Pages in `dest`, checked as the replace itself checks
    /// it: as with [`Self::insert_source`], a file under `dest`'s own protection that withholds
    /// only page extraction is accepted (#5081).
    pub fn replace_source(&self, dest: DocId, name: &str, bytes: &Arc<Vec<u8>>) -> Result<usize, EditError> {
        Ok(pdfcraft_organize::page_count(&crate::sources::open_source_into(name, bytes, self.cos(dest)?)?)?)
    }

    /// A file for Combine as PDF bytes: an image, text or Office file is converted; a PDF is
    /// returned as it is, unchecked (Combine reads it itself, with its password), as is a file
    /// named .pdf without a `%PDF-` header, which the reader may still open.
    pub fn as_pdf(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
        self.as_pdf_with(name, bytes, Office::Convert)
    }

    /// [`Self::as_pdf`] on the frame thread: Office documents are refused, as
    /// [`Self::convert_to_pdf_inline`] refuses them.
    pub fn as_pdf_inline(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
        self.as_pdf_with(name, bytes, Office::Refuse)
    }

    fn as_pdf_with(&self, name: &str, bytes: &Arc<Vec<u8>>, office: Office) -> Result<Arc<Vec<u8>>, EditError> {
        let pdf = match source_kind(name, bytes) {
            Some(SourceKind::Pdf) => true,
            Some(SourceKind::Image | SourceKind::Text | SourceKind::Markdown | SourceKind::Office) => false,
            None => name.to_ascii_lowercase().ends_with(".pdf"),
        };
        if pdf { Ok(bytes.clone()) } else { self.convert(name, bytes, office, ImagePage::Image).map(|(_, pdf)| pdf) }
    }

    /// Reduce File Size: Acrobat's defaults (colour and grey images above 225 ppi to 150 ppi,
    /// JPEG medium quality; black-and-white averaged down to 300 ppi above 450 ppi, and stored as
    /// CCITT Group 4 whenever smaller; thumbnails dropped), identical resources merged, unused
    /// objects dropped, objects packed into compressed object streams. Returns the bytes, how
    /// many objects were merged and how many images stayed as they were, past what one run may
    /// decode. The open document is not changed (Acrobat saves the reduced copy as a new file).
    ///
    /// Reduce File Size writes only a copy smaller than the document's file (#490), so only such
    /// a copy is checked before it is returned: one that does not reopen is refused with
    /// [`EditError::UnusableCopy`]. A copy that isn't smaller comes back unchecked, for the caller
    /// to report and not write.
    pub fn reduced_bytes(&self, id: DocId) -> Result<(Arc<Vec<u8>>, usize, usize), EditError> {
        let before = self.get(id).ok_or(EditError::NoDocument)?.bytes.len();
        let (bytes, report, check) = self.optimized_candidate(id, &optimize::Settings::default(), &[])?;
        if bytes.len() < before {
            check.check(&bytes, crate::CopyOf::Reduce)?;
        }
        Ok((bytes, report.merged, report.optimize.images_refused))
    }

    /// The optimization of Optimize Multiple Files and of `doc_batch`'s optimize step, on one file that is not open:
    /// `bytes` is opened in this session, optimized with `images` for colour and grey images and `mono` for
    /// black-and-white ones (everything else as Reduce File Size has it), and closed again. A result that is not
    /// smaller than `bytes` is dropped and `bytes` itself is returned. Errors are worded for the user.
    pub fn optimize_smaller(
        &mut self,
        name: &str,
        bytes: Arc<Vec<u8>>,
        images: optimize::ImageSettings,
        mono: optimize::MonoSettings,
    ) -> Result<Arc<Vec<u8>>, String> {
        let id = self.open(name, None, bytes.clone(), None).map_err(|e| e.to_string())?;
        let settings = optimize::Settings { color: images, gray: images, mono, ..Default::default() };
        let result = self.optimized_bytes(id, &settings, &[]).map_err(|e| e.to_string());
        self.close(id);
        let (candidate, _) = result?;
        Ok(if candidate.len() < bytes.len() { candidate } else { bytes })
    }

    /// Optimize PDF ▸ Advanced optimization: `settings` for images and objects, plus Remove
    /// Hidden Information's `discard` categories (user data). A full rewrite: signed documents
    /// are refused. The open document is not changed. This is [`Self::optimize_job`] run in
    /// place, without progress. The copy is checked like a save: one that does not reopen is
    /// refused with [`EditError::UnusableCopy`].
    pub fn optimized_bytes(&self, id: DocId, settings: &optimize::Settings, discard: &[Hidden]) -> Result<(Arc<Vec<u8>>, OptimizeReport), EditError> {
        let (bytes, report, check) = self.optimized_candidate(id, settings, discard)?;
        check.check(&bytes, crate::CopyOf::Optimize)?;
        Ok((bytes, report))
    }

    /// [`Self::optimized_bytes`] without the check, for a caller that may not write the copy (a
    /// step that keeps the smaller of two): the copy and the [`crate::optimizer::CopyCheck`] it
    /// must pass before it is written.
    pub fn optimized_candidate(
        &self,
        id: DocId,
        settings: &optimize::Settings,
        discard: &[Hidden],
    ) -> Result<(Arc<Vec<u8>>, OptimizeReport, crate::optimizer::CopyCheck), EditError> {
        let job = self.optimize_job(id, settings, discard)?;
        let check = job.copy_check();
        let (bytes, report) = job.run(|_| true)?;
        Ok((bytes, report, check))
    }

    /// Export comments and/or form data: XFDF and FDF carry either or both; XML, CSV and text
    /// are form data only.
    pub fn export_data(&self, id: DocId, format: DataFormat, comments: bool, fields: bool) -> Result<Vec<u8>, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => {
                pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Write(e.to_string()))?
            }
        };
        // An XFA form's data is its datasets, as Acrobat exports it: XML or an XDP.
        let xfa = doc.info.xfa.is_some();
        if format == DataFormat::Xdp && !xfa {
            return Err(EditError::Invalid("XDP holds XFA form data; this document is not an XFA form (use .xml, .csv or .txt)".into()));
        }
        // Comments and form data, the XFA datasets whole, are the document's content copied out
        // of it (Table 22, bit 5), as the text exports are.
        doc.check_copying()?;
        guard(|| match format {
            DataFormat::Xfdf => Ok(pdfcraft_xfdf::export_xfdf(&cos, comments, fields, &doc.name).into_bytes()),
            DataFormat::Fdf => pdfcraft_xfdf::export_fdf(&cos, comments, fields, &doc.name).map_err(|e| e.to_string()),
            DataFormat::Xml | DataFormat::Xdp if xfa => {
                pdfcraft_xfa::export_data(&cos, format == DataFormat::Xdp, &doc.name).map(String::into_bytes).map_err(|e| e.to_string())
            }
            other => Ok(pdfcraft_xfdf::export_data(&cos, other).into_bytes()),
        })
        .map_err(EditError::Write)?
        .map_err(EditError::Write)
    }

    /// The names of the form fields an export of `id`'s form data (any format but an XFA form's
    /// datasets) leaves out because their value was not read (`Field::value_omitted`), instead of
    /// writing them empty. Empty for an XFA export and when nothing is left out.
    pub fn export_data_left_out(&self, id: DocId) -> Vec<String> {
        let Some(doc) = self.get(id) else { return Vec::new() };
        let cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => match pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()) {
                Ok(cos) => cos,
                Err(_) => return Vec::new(),
            },
        };
        pdfcraft_xfdf::fields_left_out(&cos)
    }

    /// What Convert colours would change on `pages` of `id`, without changing the document.
    pub fn count_colours(&self, id: DocId, pages: &[usize], settings: &pdfcraft_edit::ConvertColours) -> pdfcraft_edit::ColoursConverted {
        let Some(doc) = self.get(id) else { return Default::default() };
        let Some(editor) = doc.editor.as_ref() else { return Default::default() };
        let mut cos = editor.cos.clone();
        // The preview runs the image decoders over the document's own bytes; a panic in one is
        // a count of nothing, not a crash.
        crate::doc_state::guard_logged("previewing the colour conversion", || {
            pdfcraft_edit::convert_colours(&mut cos, pages, settings, &mut crate::convert_colours_job::recolour_for).unwrap_or_default()
        })
        .unwrap_or_default()
    }

    /// What Convert spots to process would change in `id` for `inks`, and what it would refuse,
    /// without changing the document.
    pub fn count_spots_to_process(&self, id: DocId, inks: &[String]) -> Result<pdfcraft_edit::SpotsConverted, String> {
        let doc = self.get(id).ok_or("no such document")?;
        let editor = doc.editor.as_ref().ok_or("the document is not editable")?;
        let mut cos = editor.cos.clone();
        // The preview decodes the document's own images; a panic in a decoder is an error here.
        guard(|| pdfcraft_edit::convert_spots_to_process(&mut cos, inks))?.map_err(|e| e.to_string())
    }

    /// How many hairlines [`Edit::FixHairlines`] would change on `pages` of `id`, and on how many
    /// pages, without changing the document (the edit itself refuses when there is nothing to fix).
    pub fn count_hairlines(&self, id: DocId, pages: &[usize], settings: &Hairlines) -> HairlinesFixed {
        let Some(doc) = self.get(id) else { return HairlinesFixed::default() };
        let Some(editor) = doc.editor.as_ref() else { return HairlinesFixed::default() };
        let mut cos = editor.cos.clone();
        pdfcraft_edit::fix_hairlines(&mut cos, pages, settings).unwrap_or_default()
    }

    /// The spot colorants the document's colour spaces name, with how many spaces name each
    /// (what Ink aliases would work on). Nothing is changed.
    pub fn list_inks(&self, id: DocId) -> Result<pdfcraft_edit::InkList, EditError> {
        Ok(pdfcraft_edit::list_inks(self.cos(id)?))
    }

    /// Every page's boxes (media, crop, bleed, trim, art, in user space) with which of them the
    /// file sets and the page's rotation. Nothing is changed.
    pub fn page_box_report(&self, id: DocId) -> Result<Vec<pdfcraft_organize::PageBoxReport>, EditError> {
        Ok(pdfcraft_organize::page_box_report(self.cos(id)?)?)
    }

    /// What [`Edit::AliasInks`] would do (colour spaces renamed, objects rewritten, inks left with
    /// two definitions), without changing the document.
    pub fn preview_ink_aliases(&self, id: DocId, aliases: &pdfcraft_edit::InkAliases) -> Result<pdfcraft_edit::InksAliased, EditError> {
        Ok(pdfcraft_edit::preview_aliases(self.cos(id)?, aliases)?)
    }

    /// What [`Edit::RenameInk`] would change in `id`, without changing the document; an error
    /// when the names are refused or the document isn't open for editing.
    pub fn count_ink_rename(&self, id: DocId, from: &str, to: &str) -> Result<pdfcraft_edit::InkRenamed, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let editor = doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        let mut cos = editor.cos.clone();
        pdfcraft_edit::rename_ink(&mut cos, from, to).map_err(EditError::Edit)
    }

    /// XFDF with these comments (0-based page, position in the page's `/Annots`) and their
    /// replies: what Copy puts on the clipboard; [`Edit::PasteComments`] takes it back in.
    pub fn export_comments(&self, id: DocId, which: &[(usize, usize)]) -> Result<String, EditError> {
        let (cos, name) = self.copy_for_export(id)?;
        guard(|| pdfcraft_xfdf::export_xfdf_comments(&cos, which, &name)).map_err(EditError::Write)
    }

    /// The same comments and replies as FDF.
    pub fn export_comments_fdf(&self, id: DocId, which: &[(usize, usize)]) -> Result<Vec<u8>, EditError> {
        let (cos, name) = self.copy_for_export(id)?;
        guard(|| pdfcraft_xfdf::export_fdf_comments(&cos, which, &name)).map_err(EditError::Write)?.map_err(|e| EditError::Write(e.to_string()))
    }

    /// The document `id` as it stands, and its name, for an export of some of it.
    fn copy_for_export(&self, id: DocId) -> Result<(pdfcraft_cos::Document, String), EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => {
                pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Write(e.to_string()))?
            }
        };
        Ok((cos, doc.name.clone()))
    }

    /// What stops Print's comment summary joining a print of document `id` laid out as `settings`
    /// say, before anything is done: the layout ([`CommentSummary::check_layout`]), a document
    /// that withholds copying (the summary copies the comments' text out, as Summarize Comments
    /// does), and one that allows only low-resolution printing (its pages must go as pictures,
    /// which the summary's text pages would not). Independent of whether there are comments, so
    /// a caller can refuse before running Will Print actions.
    pub fn check_comment_summary(&self, id: DocId, settings: &print::Settings) -> Result<(), EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        CommentSummary::check_layout(settings)?;
        doc.check_copying()?;
        if doc.permissions().is_some_and(|p| !p.print_high_quality()) {
            return Err(EditError::Print(
                "this document only allows low-resolution printing, whose pages go as pictures, so a summary of the comments can't join it; print the summary on its own with Summarize Comments"
                    .into(),
            ));
        }
        Ok(())
    }

    /// [`Self::print_pdf`] with Print's "Include a summary of the comments": the comment-summary
    /// pages (the text [`crate::comment_summary_pages`] writes, in `sort` order, for the comments on
    /// the printed pages only) follow the document's sheets, one summary page per sheet fitted to
    /// the same paper, turned the way most of the document's sheets are (the first one when they
    /// are evenly split), whatever the layout. Returns the job and what became of the summary. A
    /// document whose printed pages have no comments prints without one
    /// ([`CommentSummary::NoComments`]). Everything [`Self::check_comment_summary`] refuses is
    /// refused first, whether or not there are comments.
    pub fn print_pdf_with_comment_summary(
        &self,
        id: DocId,
        settings: &print::Settings,
        sort: crate::SummarySort,
    ) -> Result<(Vec<u8>, CommentSummary), EditError> {
        self.print_pdf_with_comment_summary_marked(id, settings, sort, None)
    }

    /// [`Self::print_pdf_with_comment_summary`] with printer's marks on the document's sheets
    /// (see [`Self::print_pdf_marked`]); the summary pages carry none.
    pub fn print_pdf_with_comment_summary_marked(
        &self,
        id: DocId,
        settings: &print::Settings,
        sort: crate::SummarySort,
        marks: Option<&crate::PrinterMarks>,
    ) -> Result<(Vec<u8>, CommentSummary), EditError> {
        self.check_comment_summary(id, settings)?;
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let printed = self.print_pdf_marked(id, settings, marks)?;
        let on_pages: std::collections::HashSet<usize> = settings.pages.iter().copied().collect();
        let text = crate::comment_summary_pages(&doc.name, &doc.info.annotations, sort, Some(&settings.pages));
        let comments = doc.info.annotations.iter().filter(|a| a.is_comment() && on_pages.contains(&a.page)).count();
        if comments == 0 {
            return Ok((printed, CommentSummary::NoComments));
        }
        let report = self.create_report(&format!("Summary of Comments on {}", doc.name), &text)?;
        let summary = pdfcraft_cos::Document::open(report).map_err(|e| EditError::Print(e.to_string()))?;
        let pages = pdfcraft_organize::page_count(&summary)?;
        // The summary goes on the paper the job is laid out on, turned as most sheets are.
        let sizes: Vec<(f64, f64)> = doc.info.pages.iter().map(|p| (f64::from(p.width), f64::from(p.height))).collect();
        let laid = print::layout(&sizes, settings).map_err(|e| EditError::Print(e.to_string()))?;
        let landscape_sheets = laid.iter().filter(|s| s.size.0 > s.size.1).count();
        let landscape = match (landscape_sheets * 2).cmp(&laid.len()) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => laid.first().is_some_and(|s| s.size.0 > s.size.1),
        };
        let extra = print::Settings {
            pages: (0..pages).collect(),
            orientation: if landscape { print::Orientation::Landscape } else { print::Orientation::Portrait },
            layout: print::Layout::Size(print::SizeMode::Fit),
            content: print::Content::Document,
            crops: Vec::new(),
            raster: None,
            area: None,
            paper: settings.paper,
            own_paper: false,
        };
        let sheets = pdfcraft_print::impose(&summary, &extra).map_err(|e| EditError::Print(e.to_string()))?;
        let sheets = pdfcraft_cos::Document::open(Arc::new(sheets)).map_err(|e| EditError::Print(e.to_string()))?;
        let mut job = pdfcraft_cos::Document::open(Arc::new(printed)).map_err(|e| EditError::Print(e.to_string()))?;
        let at = pdfcraft_organize::page_count(&job)?;
        let summary_pages = pdfcraft_organize::page_count(&sheets)?;
        pdfcraft_organize::import_pages(&mut job, &sheets, &(0..summary_pages).collect::<Vec<_>>(), at)?;
        let bytes = self.write_new(&job)?;
        Ok((bytes.to_vec(), CommentSummary::Added { pages: summary_pages, comments }))
    }

    /// The print-ready PDF for `settings` (sheets laid out for the paper; see `pdfcraft-print`).
    pub fn print_pdf(&self, id: DocId, settings: &print::Settings) -> Result<Vec<u8>, EditError> {
        self.print_pdf_marked(id, settings, None)
    }

    /// Whether printer's marks fit around `pages` (0-based): [`pdfcraft_edit::add_printer_marks`]
    /// run on a scratch copy, so a page the marks would widen past the largest page a PDF can
    /// have is refused before anything (the Will Print actions) changes the document. Returns
    /// every page's displayed size on that copy, the pages [`Session::print_pdf_marked`] lays
    /// out, so a print job can be told which way its marked sheets run. The copy is dropped;
    /// [`Session::print_pdf_marked`] adds the marks again on the print copy.
    pub fn check_printer_marks(&self, id: DocId, pages: &[usize], marks: &crate::PrinterMarks) -> Result<Vec<(f64, f64)>, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let mut cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => {
                pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Write(e.to_string()))?
            }
        };
        let mut pages = pages.to_vec();
        pages.sort_unstable();
        pages.dedup();
        pdfcraft_edit::add_printer_marks(&mut cos, &pages, marks, true)?;
        Ok(pdfcraft_model::pages(&cos).iter().map(|p| p.display_size(&cos)).collect())
    }

    /// [`Session::print_pdf`] with printer's marks (Acrobat's Marks and Bleeds) drawn around each
    /// printed page on the print copy only: the document itself gets none. A page is widened for
    /// them as [`pdfcraft_edit::add_printer_marks`] widens it, and marks the document already
    /// carries are replaced, so a page never prints two sets. With form fields only, the fields
    /// and the marks print and the page content doesn't. The pages print as they are, so
    /// marks can't go with a print as pictures (Print as image, app-managed colour, or a document
    /// that allows only low-resolution printing).
    pub fn print_pdf_marked(&self, id: DocId, settings: &print::Settings, marks: Option<&crate::PrinterMarks>) -> Result<Vec<u8>, EditError> {
        let bytes = Arc::new(self.print_pdf_marked_unchecked(id, settings, marks)?);
        // Checked before it is saved or sent to a printer, like any new file (#2166): it reopens,
        // and both readers see the same sheets.
        check_reopens(&bytes, None, None, None)?;
        Ok(Arc::unwrap_or_clone(bytes))
    }

    fn print_pdf_marked_unchecked(&self, id: DocId, settings: &print::Settings, marks: Option<&crate::PrinterMarks>) -> Result<Vec<u8>, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if !doc.allows_printing() {
            return Err(EditError::NotPermitted("printing"));
        }
        // Table 22, bit 12 clear: only a low-level representation may be printed, so the pages
        // always go as pictures, at no more than the low resolution.
        let low_res = doc.permissions().is_some_and(|p| !p.print_high_quality()).then(|| print::Raster {
            dpi: settings.raster.as_ref().map_or(LOW_RESOLUTION_PRINT_DPI, |r| r.dpi.min(LOW_RESOLUTION_PRINT_DPI)),
            grayscale: settings.raster.as_ref().is_some_and(|r| r.grayscale),
            black_only: settings.raster.as_ref().is_some_and(|r| r.black_only),
            colour: settings.raster.as_ref().and_then(|r| r.colour.clone()),
        });
        // Print as image: the pages used become pictures first, then the picture document is
        // imposed in their place (its page k is the k-th distinct source page used).
        if let Some(raster) = low_res.as_ref().or(settings.raster.as_ref()) {
            if marks.is_some() {
                return Err(EditError::Print(MARKS_AS_PICTURES.into()));
            }
            let mut distinct: Vec<usize> = Vec::new();
            for &p in &settings.pages {
                if !distinct.contains(&p) {
                    distinct.push(p);
                }
            }
            let bytes = print_raster::rasterize(doc, &distinct, raster, settings.content).map_err(EditError::Print)?;
            let pictures = pdfcraft_cos::Document::open(Arc::new(bytes)).map_err(|e| EditError::Print(e.to_string()))?;
            let remapped = print::Settings {
                pages: settings.pages.iter().map(|p| distinct.iter().position(|d| d == p).unwrap_or(0)).collect(),
                content: print::Content::Document,
                raster: None,
                ..settings.clone()
            };
            return pdfcraft_print::impose(&pictures, &remapped).map_err(|e| EditError::Print(e.to_string()));
        }
        let mut cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => {
                pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Write(e.to_string()))?
            }
        };
        // Comments and fields without an appearance print as the page shows them (and as Print
        // as Image already printed them): the vector print drew only appearance streams, so a
        // text box without one was on screen but not on paper. ISO 32000-2 §12.5.3: an
        // annotation with the Print flag is printed.
        if let Some(displayed) = crate::doc_state::guard_logged("drawing the print copy", || crate::document::as_displayed(&cos)).flatten() {
            cos = displayed;
        }
        // #3046: the layers print as they are shown. Once the Layers panel (or a set-layer
        // action) has changed one, the print copy's default configuration says which are on, so a
        // hidden layer stays off on paper too; untouched, the document's own configuration prints.
        // On top of either, the configuration's auto state for the Print event sets the layers it
        // names (`print_layer_states`), as printing does in a viewer (ISO 32000-2 §8.11.4.4).
        if let Some(printed) = print_layer_states(&cos, &doc.info.layers) {
            set_default_layer_state(&mut cos, &printed);
        } else if !doc.config.layers.is_empty() {
            set_default_layer_state(&mut cos, &doc.info.layers);
        }
        // Signature states as the screen shows them, so not when its display copy could not be
        // written. This copy is only printed, never saved.
        if doc.signatures.iter().any(|s| s.verdict_shown) {
            let _ = pdfcraft_sign::show_status_layers(&mut cos, &mut doc.signatures.to_vec(), &doc.captions);
        }
        let marked;
        let mut settings = settings;
        if let Some(marks) = marks {
            // Form fields only prints no page content, so the page content goes before the
            // marks are added, and the marks then print as the page content does.
            if settings.content == print::Content::FormFieldsOnly {
                pdfcraft_print::keep_printed(&mut cos, print::Content::FormFieldsOnly);
                marked = print::Settings { content: print::Content::Document, ..settings.clone() };
                settings = &marked;
            }
            let mut pages = settings.pages.clone();
            pages.sort_unstable();
            pages.dedup();
            pdfcraft_edit::add_printer_marks(&mut cos, &pages, marks, true)?;
        }
        pdfcraft_print::impose(&cos, settings).map_err(|e| EditError::Print(e.to_string()))
    }

    /// For each page, whether its text mostly runs bottom-to-top ([`pdfcraft_print::text_reads_up`]);
    /// only `pages` are read, the others are `false`.
    pub fn print_text_up(&self, id: DocId, pages: &[usize]) -> Vec<bool> {
        let Some(doc) = self.get(id) else { return Vec::new() };
        let cos = match doc.editor.as_ref() {
            Some(e) => e.cos.clone(),
            None => match pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref()) {
                Ok(c) => c,
                Err(_) => return Vec::new(),
            },
        };
        // The page tree is read once, and each page is looked up, not searched for, in `pages`.
        let mut out = vec![false; doc.info.pages.len()];
        let wanted: Vec<usize> = pages.iter().copied().filter(|&p| p < out.len()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for (p, up) in wanted.iter().zip(pdfcraft_print::texts_read_up(&cos, &wanted)) {
            out[*p] = up;
        }
        out
    }

    /// Combine whole files, in order, into new PDF bytes (one bookmark per file).
    pub fn combine(&self, sources: &[(String, Arc<Vec<u8>>)]) -> Result<Arc<Vec<u8>>, EditError> {
        let docs = sources.iter().map(|(n, b)| open_source(n, b)).collect::<Result<Vec<_>, _>>()?;
        let named: Vec<(&str, &pdfcraft_cos::Document)> = sources.iter().map(|(n, _)| n.as_str()).zip(docs.iter()).collect();
        let out = pdfcraft_organize::combine(&named)?;
        self.write_new(&out)
    }

    /// Combine Files with a page range per file ("1-3, 6"; `None` or empty for all pages).
    pub fn combine_ranges(&self, sources: &[CombineSource]) -> Result<Arc<Vec<u8>>, EditError> {
        self.combine_unlocked(sources, &[])
    }

    /// Combine sources one at a time, in order (Create ▸ Multiple files), to the same result as
    /// [`Self::combine_ranges`]. Each item is a source's bookmark title, its PDF bytes (see
    /// [`Self::convert_to_pdf`]) and its page range (`None` for all pages). Items are pulled one at a
    /// time: a source is opened, its pages are copied into the result, and its bytes are released
    /// before the next item is read. So the number of sources is not limited, and one source's
    /// document is held at a time. An item's error stops the combine and is returned as it is.
    /// `Ok(None)` when there are no sources.
    pub fn combine_each<I, E>(&self, sources: I) -> Result<Option<Arc<Vec<u8>>>, E>
    where
        I: IntoIterator<Item = Result<CombineSource, E>>,
        E: From<EditError>,
    {
        let mut combiner = pdfcraft_organize::Combiner::new();
        let mut added = false;
        for source in sources {
            let (title, bytes, range) = source?;
            let doc = open_source(&title, &bytes)?;
            let range = range.as_deref().map(str::trim).filter(|r| !r.is_empty());
            let pages = match range {
                Some(r) => {
                    let n = pdfcraft_organize::page_count(&doc).map_err(EditError::from)?;
                    let p = pdfcraft_print::select_pages(n, Some(r), &[], pdfcraft_print::Subset::All, false)
                        .map_err(|e| EditError::Print(format!("{title}: {e}")))?;
                    Some(p)
                }
                None => None,
            };
            combiner.add(&title, &doc, pages.as_deref()).map_err(EditError::from)?;
            added = true;
        }
        if !added {
            return Ok(None);
        }
        let out = combiner.finish().map_err(EditError::from)?;
        Ok(Some(self.write_new(&out)?))
    }

    /// [`Self::combine_ranges`] with the password each encrypted source is opened with, by
    /// position (missing or `None`: no password). The result is not encrypted.
    pub fn combine_unlocked(&self, sources: &[CombineSource], passwords: &[Option<&str>]) -> Result<Arc<Vec<u8>>, EditError> {
        Ok(self.combine_unlocked_reporting(sources, passwords, pdfcraft_organize::FieldConflicts::Rename)?.bytes)
    }

    /// The pre-flight over byte sources: what combining them, in order, would rename in each one
    /// (whole files; page ranges are the combine's to apply). A source that cannot be opened
    /// previews as nothing — its row already says why it cannot be combined.
    pub fn combine_field_conflicts(&self, sources: &[CombineSource], passwords: &[Option<&str>]) -> Vec<Vec<(String, String)>> {
        let docs: Vec<Option<pdfcraft_cos::Document>> =
            sources.iter().enumerate().map(|(i, (n, b, _))| open_source_with(n, b, passwords.get(i).copied().flatten()).ok()).collect();
        let refs: Vec<&pdfcraft_cos::Document> = docs.iter().filter_map(Option::as_ref).collect();
        let mut opened = pdfcraft_organize::combine_field_conflicts(&refs).into_iter();
        // One preview per source, in step with it: a file that cannot be opened has none.
        docs.iter().map(|d| if d.is_some() { opened.next().unwrap_or_default() } else { Default::default() }).collect()
    }

    /// [`Self::combine_unlocked`] reporting what the conflict resolution renamed.
    pub fn combine_unlocked_reporting(
        &self,
        sources: &[CombineSource],
        passwords: &[Option<&str>],
        field_conflicts: pdfcraft_organize::FieldConflicts,
    ) -> Result<Combined, EditError> {
        let docs = sources
            .iter()
            .enumerate()
            .map(|(i, (n, b, _))| open_source_with(n, b, passwords.get(i).copied().flatten()))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pages = Vec::with_capacity(docs.len());
        for ((name, _, range), d) in sources.iter().zip(&docs) {
            let range = range.as_deref().map(str::trim).filter(|r| !r.is_empty());
            pages.push(match range {
                Some(r) => {
                    let n = pdfcraft_organize::page_count(d)?;
                    let p = pdfcraft_print::select_pages(n, Some(r), &[], pdfcraft_print::Subset::All, false)
                        .map_err(|e| EditError::Print(format!("{name}: {e}")))?;
                    Some(p)
                }
                None => None,
            });
        }
        let named: Vec<(&str, &pdfcraft_cos::Document, Option<&[usize]>)> =
            sources.iter().zip(docs.iter()).zip(&pages).map(|(((n, _, _), d), p)| (n.as_str(), d, p.as_deref())).collect();
        let out = pdfcraft_organize::combine_selected_with(&named, field_conflicts)?;
        let bytes = self.write_new(&out.doc)?;
        Ok(Combined { bytes, renamed_fields: out.renamed_fields })
    }

    /// [`Self::combine_unlocked`] where sources with the same `groups` key (by position) are one
    /// file split into several runs placed apart: each file is opened and copied once, so it keeps
    /// one bookmark, and its links between its own pages and its fields whole across its runs; its
    /// attachments come along when its runs use all of its pages (see
    /// `pdfcraft_organize::combine_grouped`). A group's later sources use its first source's bytes
    /// and password; a source without a key is a file of its own.
    pub fn combine_grouped(&self, sources: &[CombineSource], groups: &[u64], passwords: &[Option<&str>]) -> Result<Arc<Vec<u8>>, EditError> {
        Ok(self.combine_grouped_reporting(sources, groups, passwords, pdfcraft_organize::FieldConflicts::Rename)?.bytes)
    }

    /// [`Self::combine_grouped`] reporting what the conflict resolution renamed.
    pub fn combine_grouped_reporting(
        &self,
        sources: &[CombineSource],
        groups: &[u64],
        passwords: &[Option<&str>],
        field_conflicts: pdfcraft_organize::FieldConflicts,
    ) -> Result<Combined, EditError> {
        let (mut keys, mut docs, mut file): (Vec<Option<u64>>, Vec<pdfcraft_cos::Document>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (name, bytes, _)) in sources.iter().enumerate() {
            let key = groups.get(i).copied();
            let known = key.and_then(|k| keys.iter().position(|g| *g == Some(k)));
            let at = match known {
                Some(at) => at,
                None => {
                    docs.push(open_source_with(name, bytes, passwords.get(i).copied().flatten())?);
                    keys.push(key);
                    docs.len() - 1
                }
            };
            file.push(at);
        }
        let mut pages = Vec::with_capacity(sources.len());
        for ((name, _, range), at) in sources.iter().zip(&file) {
            let range = range.as_deref().map(str::trim).filter(|r| !r.is_empty());
            let Some(d) = docs.get(*at) else { return Err(EditError::Write(format!("{name}: not opened"))) };
            pages.push(match range {
                Some(r) => {
                    let n = pdfcraft_organize::page_count(d)?;
                    let p = pdfcraft_print::select_pages(n, Some(r), &[], pdfcraft_print::Subset::All, false)
                        .map_err(|e| EditError::Print(format!("{name}: {e}")))?;
                    Some(p)
                }
                None => None,
            });
        }
        let mut runs: Vec<pdfcraft_organize::Run<'_>> = Vec::with_capacity(sources.len());
        for (((name, _, _), at), p) in sources.iter().zip(&file).zip(&pages) {
            let Some(d) = docs.get(*at) else { return Err(EditError::Write(format!("{name}: not opened"))) };
            runs.push((*at, name.as_str(), d, p.as_deref()));
        }
        let out = pdfcraft_organize::combine_grouped_with(&runs, field_conflicts)?;
        let bytes = self.write_new(&out.doc)?;
        Ok(Combined { bytes, renamed_fields: out.renamed_fields })
    }

    /// New PDF bytes containing copies of `pages` of the document (Extract Pages).
    pub fn extract(&self, id: DocId, pages: &[usize]) -> Result<Arc<Vec<u8>>, EditError> {
        let src = self.cos(id)?;
        if src.permissions().is_some_and(|p| !p.extract_pages()) {
            return Err(EditError::NotPermitted("extracting pages"));
        }
        let out = pdfcraft_organize::extract_pages(src, pages)?;
        self.write_new(&out)
    }

    /// New PDF bytes containing copies of `pages` from `bytes` (e.g. pages copied to the page
    /// clipboard), authenticated with `password` if encrypted and enforcing document assembly
    /// permissions.
    pub fn extract_from_bytes(&self, name: &str, bytes: &Arc<Vec<u8>>, password: Option<&str>, pages: &[usize]) -> Result<Arc<Vec<u8>>, EditError> {
        let src = open_source_with(name, bytes, password)?;
        let out = pdfcraft_organize::extract_pages(&src, pages)?;
        self.write_new(&out)
    }

    /// Split the document into several new PDFs.
    pub fn split(&self, id: DocId, by: &pdfcraft_organize::SplitBy) -> Result<Vec<SplitPart>, EditError> {
        let src = self.cos(id)?;
        if src.permissions().is_some_and(|p| !p.extract_pages()) {
            return Err(EditError::NotPermitted("splitting the document"));
        }
        let n = pdfcraft_organize::page_count(src)?;
        pdfcraft_organize::split_ranges(n, by)
            .into_iter()
            .map(|r| {
                let doc = pdfcraft_organize::extract_pages(src, &r.clone().collect::<Vec<_>>())?;
                Ok((r.start + 1, r.end, self.write_new(&doc)?))
            })
            .collect()
    }

    /// Split into parts of at most `max_bytes` each (Acrobat's "File size"): pages are taken in
    /// order while their size (as single-page files, an over-estimate because shared fonts and
    /// images count once per part) fits; a page larger than the limit is a part of its own.
    pub fn split_by_size(&self, id: DocId, max_bytes: usize) -> Result<Vec<SplitPart>, EditError> {
        let src = self.cos(id)?;
        if src.permissions().is_some_and(|p| !p.extract_pages()) {
            return Err(EditError::NotPermitted("splitting the document"));
        }
        let n = pdfcraft_organize::page_count(src)?;
        let mut cuts = Vec::new();
        let mut used = 0usize;
        for p in 0..n {
            let size = self.write_unchecked(&pdfcraft_organize::extract_pages(src, &[p])?)?.len();
            if used > 0 && used + size > max_bytes {
                cuts.push(p);
                used = 0;
            }
            used += size;
        }
        self.split(id, &pdfcraft_organize::SplitBy::Before(cuts))
    }

    /// The document's object model, for copying its pages out: refused when its page tree is not
    /// the one shown ([`crate::document::Document::check_page_tree`]).
    fn cos(&self, id: DocId) -> Result<&pdfcraft_cos::Document, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        doc.check_page_tree()?;
        doc.editor.as_ref().map(|e| &e.cos).ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))
    }

    /// A new file (Combine, Extract, Split, Create) as bytes, checked like a save before anyone
    /// writes it (#1698, #2166): it reopens, and shows the pages it was built from.
    pub(crate) fn write_new(&self, doc: &pdfcraft_cos::Document) -> Result<Arc<Vec<u8>>, EditError> {
        let bytes = self.write_unchecked(doc)?;
        let expected = pdfcraft_organize::page_count(doc)?;
        check_reopens(&bytes, None, None, Some(expected))?;
        Ok(bytes)
    }

    /// [`Self::write_new`] without the check, for bytes nobody writes: measuring a part's size.
    /// Like a save, a new file never carries a typed Password-field value (#3926): Extract and
    /// Split copy the fields of the pages they take.
    fn write_unchecked(&self, doc: &pdfcraft_cos::Document) -> Result<Arc<Vec<u8>>, EditError> {
        let opts = SaveOptions { mod_date: self.now().map(pdfcraft_cos::pdf_date), ..SaveOptions::default() };
        let doc = writable(doc)?;
        write_full(&doc, &opts).map(Arc::new).map_err(|e| EditError::Write(e.to_string()))
    }
}
