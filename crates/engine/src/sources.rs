//! Other files to combine with or copy pages from: opening them, and why one can't be used.

use std::sync::Arc;

use crate::{EditError, SourceProblem};

/// A file to combine: its name (the bookmark title), bytes, and page range (`None`: all).
pub type CombineSource = (String, Arc<Vec<u8>>, Option<String>);

/// What a combine produced: the new PDF bytes, and the fields renamed to keep colliding names
/// separate (old fully-qualified name → new one), in order across the sources.
#[derive(Debug)]
pub struct Combined {
    pub bytes: Arc<Vec<u8>>,
    pub renamed_fields: Vec<(String, String)>,
}

/// Where to find LibreOffice: its program, or `None` when it isn't installed. The default looks
/// where `pdfcraft_create::libreoffice` does; a session can be given another (a fake, in tests).
pub type OfficeLocator = Arc<dyn Fn() -> Option<std::path::PathBuf> + Send + Sync>;

/// What converting a batch of Office documents made: each document's PDF, or why it failed.
pub type OfficeBatch = Vec<Result<Arc<Vec<u8>>, EditError>>;

/// Converts Office documents to PDF with a LibreOffice found through its [`OfficeLocator`]. It is
/// cheap to clone and `Send`, so a worker thread can hold one while the frame thread goes on.
#[derive(Clone, Default)]
pub struct OfficeRunner(Option<OfficeLocator>);

impl OfficeRunner {
    /// A runner that finds LibreOffice with `locator`.
    pub fn with_locator(locator: OfficeLocator) -> Self {
        Self(Some(locator))
    }

    fn locate(&self) -> Option<std::path::PathBuf> {
        match &self.0 {
            Some(locator) => locator(),
            #[cfg(not(target_arch = "wasm32"))]
            None => pdfcraft_create::libreoffice(),
            #[cfg(target_arch = "wasm32")]
            None => None,
        }
    }

    /// Whether a LibreOffice can be found now.
    pub fn is_available(&self) -> bool {
        self.locate().is_some()
    }

    /// Convert the Office document `bytes` named `name` (Word, Excel, PowerPoint, OpenDocument,
    /// RTF) to PDF with LibreOffice, and check the result opens. It runs a separate process for
    /// seconds, so callers keep it off the frame thread. Desktop only: on the web it returns an
    /// error.
    pub fn convert(&self, name: &str, bytes: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
        let pdf = Arc::new(pdfcraft_create::office_to_pdf_located(&|| self.locate(), name, bytes)?);
        open_source(name, &pdf)?;
        Ok(pdf)
    }

    /// Convert every file, in order. All or nothing on what is missing: when LibreOffice can't be
    /// found, that is the one error and nothing is converted. A file that fails to convert is its
    /// own `Err` in the list.
    pub fn convert_all(&self, files: &[(String, Arc<Vec<u8>>)]) -> Result<OfficeBatch, EditError> {
        if !files.is_empty() && !self.is_available() {
            let name = files.first().map_or("", |(name, _)| name.as_str());
            return Err(pdfcraft_create::libreoffice_missing(name).into());
        }
        Ok(files.iter().map(|(name, bytes)| self.convert(name, bytes)).collect())
    }
}

/// Convert the Office document `bytes` named `name` (Word, Excel, PowerPoint, OpenDocument,
/// RTF) to PDF with an installed LibreOffice, and check the result opens. It runs a separate
/// process for seconds, so callers keep it off the frame thread. Desktop only: on the web it
/// returns an error.
pub fn office_to_pdf(name: &str, bytes: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
    OfficeRunner::default().convert(name, bytes)
}

/// Parse another PDF to copy pages from.
pub(crate) fn open_source(name: &str, bytes: &Arc<Vec<u8>>) -> Result<pdfcraft_cos::Document, EditError> {
    open_source_with(name, bytes, None)
}

/// [`open_source`], authenticating with `password` (user or owner) for an encrypted file.
pub(crate) fn open_source_with(name: &str, bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<pdfcraft_cos::Document, EditError> {
    source_document(bytes, password).map_err(|p| EditError::Source(format!("{name}: {p}")))
}

/// [`open_source`] for pages inserted into `dest`. A source that withholds page extraction but
/// allows assembly is accepted when `dest` will be saved under the very same protection (file
/// key and `/Encrypt` values), as when pages cut or copied from a document are pasted back into
/// it: they never leave its protection (#5081).
pub(crate) fn open_source_into(name: &str, bytes: &Arc<Vec<u8>>, dest: &pdfcraft_cos::Document) -> Result<pdfcraft_cos::Document, EditError> {
    let same_protection = |src: &pdfcraft_cos::Document| match (src.security(), dest.output_handler()) {
        (Some(s), Some(d)) => s.file_key() == d.file_key() && s.dict() == d.dict(),
        _ => false,
    };
    let permitted = |src: &pdfcraft_cos::Document| copies_pages(src) || src.permissions().is_some_and(|p| p.assemble() && same_protection(src));
    source_document_if(bytes, None, permitted).map_err(|p| EditError::Source(format!("{name}: {p}")))
}

/// Import the comments of `src` onto the pages of `doc` with the same numbers. Reports how many
/// had no page to go on and whose actions were left behind.
pub(crate) fn import_pdf_comments(doc: &mut pdfcraft_cos::Document, src: &pdfcraft_cos::Document) -> Result<pdfcraft_xfdf::Report, EditError> {
    let off_page = pdfcraft_organize::comments_past(src, pdfcraft_model::pages(doc).len())?;
    let imported = pdfcraft_organize::import_comments(doc, src)?;
    if imported.comments == 0 {
        return Err(pdfcraft_xfdf::DataError::NothingImported.into());
    }
    Ok(pdfcraft_xfdf::Report { comments: imported.comments, off_page, actions_dropped: imported.actions_dropped, ..Default::default() })
}

/// Parse another PDF to import comments from, whatever its permissions allow.
pub(crate) fn comment_source(bytes: &Arc<Vec<u8>>) -> Result<pdfcraft_cos::Document, SourceProblem> {
    match std::panic::catch_unwind(|| pdfcraft_cos::Document::open(bytes.clone())) {
        Ok(Ok(d)) => Ok(d),
        Ok(Err(pdfcraft_cos::CosError::NeedsPassword)) => Err(SourceProblem::Password),
        Ok(Err(e)) => Err(SourceProblem::Unreadable(e.to_string())),
        Err(_) => Err(SourceProblem::Unreadable("the file could not be read".into())),
    }
}

/// Whether pages of `doc` may be copied into another document: the rule placement, Combine and
/// Extract share.
pub(crate) fn copies_pages(doc: &pdfcraft_cos::Document) -> bool {
    doc.permissions().is_none_or(|p| p.extract_pages())
}

/// The same mark-source file-kind check used at placement: images pass through to the image
/// decoder, while a PDF marker anywhere in its first 1024 bytes identifies a page source.
pub(crate) fn is_pdf_page_source(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

fn source_document(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<pdfcraft_cos::Document, SourceProblem> {
    source_document_if(bytes, password, copies_pages)
}

/// Open `bytes` as a page source, refused as [`SourceProblem::NotPermitted`] unless `permitted`.
fn source_document_if(
    bytes: &Arc<Vec<u8>>,
    password: Option<&str>,
    permitted: impl Fn(&pdfcraft_cos::Document) -> bool,
) -> Result<pdfcraft_cos::Document, SourceProblem> {
    match std::panic::catch_unwind(|| pdfcraft_cos::Document::open_with_password(bytes.clone(), password)) {
        Ok(Ok(d)) if !permitted(&d) => Err(SourceProblem::NotPermitted),
        Ok(Ok(d)) => Ok(d),
        Ok(Err(pdfcraft_cos::CosError::NeedsPassword)) => Err(SourceProblem::Password),
        Ok(Err(pdfcraft_cos::CosError::WrongPassword)) => Err(SourceProblem::WrongPassword),
        Ok(Err(e)) => Err(SourceProblem::Unreadable(e.to_string())),
        Err(_) => Err(SourceProblem::Unreadable("the file could not be read".into())),
    }
}

/// Whether `bytes` can be combined, opened with `password` (user or owner) if given, and if not
/// why: what Combine would refuse it for, so the Combine files list can say so before Combine
/// is pressed. The owner (permissions) password lifts the restriction on copying pages.
pub fn combine_source_check(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<(), SourceProblem> {
    source_document(bytes, password).map(|_| ())
}

/// Whether `bytes` can be used as a custom-stamp source without a destination document. Non-PDF
/// files (images) are not checked here; placement decodes them. PDF page sources use the same
/// extraction permission as `mark_source` at placement. This deliberately cannot apply the
/// same-protection exception for page insertion because the custom-stamp library has no destination
/// yet.
pub fn mark_source_check(bytes: &Arc<Vec<u8>>) -> Result<(), SourceProblem> {
    if !is_pdf_page_source(bytes) {
        return Ok(());
    }
    source_document(bytes, None).map(|_| ())
}

/// The number of pages of `bytes`, opened with `password` (user or owner) if given, whatever
/// its permissions allow; `None` when it can't be read.
pub fn source_page_count(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Option<usize> {
    let doc = std::panic::catch_unwind(|| pdfcraft_cos::Document::open_with_password(bytes.clone(), password)).ok()?.ok()?;
    pdfcraft_organize::page_count(&doc).ok()
}
