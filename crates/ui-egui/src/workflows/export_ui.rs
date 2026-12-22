//! Export a PDF ▸ Image (PNG, JPEG, TIFF), Text and Excel (Acrobat's Export a PDF tool).
//!
//! The export runs as a job and reports progress in the notice bar; the files go through the host's
//! file service, which downloads them on the web.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::host::queue::Priority;
use craft::host::{PickRequest, WriteIntent};
use craft::pages::PageRange;
use craft::pages::ui::range::{PageRangeChoices, PageRangeOptions};
use craft::ui::contract::Bind;
use craft::ui::dialog::{DialogResult, dialog_id};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use craft::ui::value_drag::SliderScale;
use pdfcraft_engine::compare::XlsxSheets;
use pdfcraft_engine::export::{ExportSource, Exporter, ImageFormat};

use super::job_count::JobCount;
use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};

/// The queue of exports, keyed by document, each answering with its summary line.
pub(crate) type ExportJobs = craft::host::queue::JobQueue<crate::DocId, ExportEnd>;

/// How an export job ended.
pub(crate) enum ExportEnd {
    /// The notice saying what was exported, or why not.
    Said(String),
    /// The folder already holds files of these names, so nothing was written: ask, then export
    /// again with them confirmed.
    Taken { names: Vec<String>, task: Box<ExportTask_>, dir: PathBuf, confirmed: HashSet<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Image,
    Text,
    /// Export all images: the images pages use, as files.
    AllImages,
    /// Excel: the pages on one sheet or a sheet each, saved as one workbook.
    Excel,
}

impl ExportKind {
    const ALL: [ExportKind; 4] = [ExportKind::Image, ExportKind::Text, ExportKind::AllImages, ExportKind::Excel];

    /// The dialog's key: the command that opens it. Each kind has its own so a result says which it answers.
    fn key(self) -> &'static str {
        match self {
            ExportKind::Image => "export.image",
            ExportKind::Text => "export.text",
            ExportKind::AllImages => "export.all_images",
            ExportKind::Excel => "export.xlsx",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportDraft {
    pub dpi: f64,
    pub range: PageRange,
    pub format: ImageFormat,
    /// The JPEG quality last used, kept while another format is chosen.
    pub quality: u8,
    /// Export all images ▸ skip images with fewer pixels than this on their shorter side.
    pub min_side: u32,
    /// Excel ▸ one sheet for the whole document (the default) or a sheet per page.
    pub sheets: XlsxSheets,
}

impl Default for ExportDraft {
    fn default() -> Self {
        Self {
            dpi: 150.0,
            range: PageRange::default(),
            format: ImageFormat::Png,
            quality: DEFAULT_QUALITY,
            min_side: 0,
            sheets: XlsxSheets::default(),
        }
    }
}

impl ExportDraft {
    /// The image settings kept between runs (the page range belongs to one document).
    pub(crate) fn to_pref(&self) -> serde_json::Value {
        serde_json::json!({ "dpi": self.dpi as u32, "format": format_id(self.format), "quality": self.quality, "min_side": self.min_side })
    }

    /// Restore from [`Self::to_pref`]'s form; anything the dialog does not offer is left at its default.
    pub(crate) fn apply_pref(&mut self, v: &serde_json::Value) {
        let number = |key: &str| v[key].as_u64().and_then(|n| u32::try_from(n).ok());
        if let Some(dpi) = number("dpi").filter(|n| DPIS.contains(n)) {
            self.dpi = f64::from(dpi);
        }
        if let Some(quality) = number("quality").and_then(|n| u8::try_from(n).ok()).filter(|q| (10..=100).contains(q)) {
            self.quality = quality;
        }
        if let Some(side) = number("min_side").filter(|n| MIN_SIDES.contains(n)) {
            self.min_side = side;
        }
        match v["format"].as_str() {
            Some("jpeg") => self.format = ImageFormat::Jpeg { quality: self.quality },
            Some("tiff") => self.format = ImageFormat::Tiff,
            Some("png") => self.format = ImageFormat::Png,
            _ => {}
        }
    }
}

const DPIS: [u32; 5] = [72, 96, 150, 300, 600];
const MIN_SIDES: [u32; 6] = [0, 16, 32, 64, 128, 256];
const DEFAULT_QUALITY: u8 = 85;

fn min_side_label(n: u32) -> String {
    if n == 0 { tl!("No limit").to_string() } else { crate::i18n::trn(crate::i18n::current(), u64::from(n), "{n} pixel", "{n} pixels") }
}

fn format_id(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg { .. } => "jpeg",
        ImageFormat::Tiff => "tiff",
    }
}

fn sheets_id(sheets: XlsxSheets) -> &'static str {
    match sheets {
        XlsxSheets::WholeDocument => "whole",
        XlsxSheets::PerPage => "pages",
    }
}

/// The dialog's rows for `kind` over a document of `count` pages.
fn params(kind: ExportKind, count: usize, current: usize) -> Vec<Param> {
    let mut rows = Vec::new();
    match kind {
        ExportKind::Image => {
            let dpis =
                DPIS.iter().map(|n| (n.to_string(), Label::from(crate::i18n::fmt(tl!("{dpi} pixels/inch"), &[("dpi", &n.to_string())])))).collect();
            rows.push(Param::new("dpi", tl!("Resolution"), ParamKind::choice(dpis, Some("150".into()))));
            let formats = ["png", "jpeg", "tiff"]
                .iter()
                .map(|id| {
                    let label = match *id {
                        "png" => ImageFormat::Png.label(),
                        "jpeg" => ImageFormat::Jpeg { quality: DEFAULT_QUALITY }.label(),
                        _ => ImageFormat::Tiff.label(),
                    };
                    (id.to_string(), Label::from(label))
                })
                .collect();
            rows.push(Param::new("format", tl!("Format"), ParamKind::choice(formats, Some("png".into()))));
            rows.push(
                Param::new("quality", tl!("Quality"), ParamKind::range(10.0, 100.0, f64::from(DEFAULT_QUALITY), SliderScale::Linear))
                    .decimals(0)
                    .visible_when("format", "jpeg"),
            );
        }
        ExportKind::AllImages => {
            let sides = MIN_SIDES.iter().map(|n| (n.to_string(), Label::from(min_side_label(*n)))).collect();
            rows.push(Param::new("min", tl!("Exclude images smaller than"), ParamKind::choice(sides, Some("0".into()))));
        }
        ExportKind::Excel => {
            let sheets = vec![
                ("whole".to_string(), Label::from(tl!("One sheet for the whole document"))),
                ("pages".to_string(), Label::from(tl!("One sheet per page"))),
            ];
            rows.push(
                Param::new("sheets", tl!("Sheets"), ParamKind::radio(sheets, Some("whole".into())))
                    .option_description("whole", tl!("A table that runs across pages stays together; the pages follow one another down the sheet."))
                    .option_description("pages", tl!("Each page on its own sheet, named Page 1, Page 2…")),
            );
        }
        ExportKind::Text => {}
    }
    rows.push(PageRangeOptions::param("pages", tl!("Pages"), count, current, PageRangeChoices::Acrobat));
    rows
}

/// The dialog's opening values: the last used ones.
fn fields_of(d: &ExportDraft) -> DialogFields {
    let mut fields = DialogFields::new();
    fields.set("dpi", FieldValue::Text((d.dpi as u32).to_string()));
    fields.set("format", FieldValue::Text(format_id(d.format).into()));
    fields.set("quality", FieldValue::Number(f64::from(d.quality)));
    fields.set("min", FieldValue::Text(d.min_side.to_string()));
    fields.set("sheets", FieldValue::Text(sheets_id(d.sheets).into()));
    fields.set("pages", PageRangeOptions::field_value(&d.range));
    fields
}

/// Opens the Export dialog for `kind` over the active document.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context, kind: ExportKind) {
    let (count, current) = match app.active_ids() {
        Some((i, id)) => (app.session.get(id).map_or(0, |d| d.info.pages.len()), app.views[i].current()),
        None => (0, 0),
    };
    let fields = fields_of(&app.export_draft);
    let dialog = HostedParamDialog::new(ctx, kind.key(), fields, move |fields| {
        let chosen = PageRangeOptions::value(fields, "pages").map_or(0, |r| r.pages(count, current, &[]).len());
        let usable = chosen > 0;
        let (title, note) = match kind {
            ExportKind::Image => {
                let f = match fields.text("format") {
                    Some("jpeg") => ImageFormat::Jpeg { quality: DEFAULT_QUALITY },
                    Some("tiff") => ImageFormat::Tiff,
                    _ => ImageFormat::Png,
                };
                // One page is one file, which the Save dialog names (the web only downloads).
                let note = if chosen == 1 && !cfg!(target_arch = "wasm32") {
                    tl!("One {f} file. You choose its name next.")
                } else {
                    tl!("One {f} file per page, named after the document.")
                };
                (tl!("Export to Image"), crate::i18n::fmt(note, &[("f", f.label())]))
            }
            ExportKind::Text => (tl!("Export to Text"), tl!("Plain text in reading order; pages are separated by form feeds.").to_string()),
            ExportKind::AllImages => (
                tl!("Export All Images"),
                tl!("Each image once, named after the document and page. JPEG images are saved unchanged; others as PNG.").to_string(),
            ),
            ExportKind::Excel => (
                tl!("Export to Excel"),
                tl!("Tables become cells; numbers, amounts, percentages and dates become values Excel can compute with, shown as on the page.")
                    .to_string(),
            ),
        };
        ParamDialog::new(kind.key(), title, params(kind, count, current))
            .shaped(|dialog| dialog.roomy(true))
            .values(Bind::bound(fields))
            .ok_label(tl!("Export").into())
            .ok_enabled(usable)
            .footer_note(note)
    });
    crate::dialogs::host::open(app, dialog);
}

/// The kind of Export dialog on the host, if one is open.
#[cfg(test)]
pub(crate) fn open_kind(app: &PdfCraftApp) -> Option<ExportKind> {
    ExportKind::ALL.into_iter().find(|k| app.dialogs.get_by_id::<HostedParamDialog>(dialog_id(k.key())).is_some())
}

/// Takes what the Export dialogs answered this pass: OK stores the values and starts the export.
pub(crate) fn pass(ctx: &egui::Context, app: &mut PdfCraftApp) {
    for kind in ExportKind::ALL {
        let Some(DialogResult::Ok(result)) = app.dialogs.take_by_id::<HostedParamDialog>(dialog_id(kind.key())) else { continue };
        let f = &result.fields;
        let d = &mut app.export_draft;
        if let Some(range) = PageRangeOptions::value(f, "pages") {
            d.range = range;
        }
        if let Some(dpi) = f.text("dpi").and_then(|t| t.parse::<f64>().ok()) {
            d.dpi = dpi;
        }
        if let Some(n) = f.text("min").and_then(|t| t.parse::<u32>().ok()) {
            d.min_side = n;
        }
        match f.text("sheets") {
            Some("pages") => d.sheets = XlsxSheets::PerPage,
            Some("whole") => d.sheets = XlsxSheets::WholeDocument,
            _ => {}
        }
        match f.text("format") {
            Some("jpeg") => {
                d.quality = f.number("quality").unwrap_or(f64::from(d.quality)).clamp(10.0, 100.0).round() as u8;
                d.format = ImageFormat::Jpeg { quality: d.quality };
            }
            Some("tiff") => d.format = ImageFormat::Tiff,
            Some(_) => d.format = ImageFormat::Png,
            None => {}
        }
        app.start_export(ctx, kind);
    }
}

/// Write the files (`name`, bytes) produced for `pages`, reporting progress.
struct ExportTask<'a> {
    src: ExportSource,
    kind: ExportKind,
    dpi: f64,
    format: ImageFormat,
    min_side: u32,
    pages: Vec<usize>,
    stem: String,
    file: Option<String>,
    status: &'a JobCount,
    lang: crate::i18n::Lang,
}

/// The names among `names` that `taken` says are already there, each once, as the error.
fn all_free(names: impl Iterator<Item = String>, taken: &dyn Fn(&str) -> bool) -> Result<(), Vec<String>> {
    let mut seen = HashSet::new();
    let there: Vec<String> = names.filter(|name| taken(name) && seen.insert(name.clone())).collect();
    if there.is_empty() { Ok(()) } else { Err(there) }
}

/// Run one export, handing each file it makes to `sink` by name, and return the message that
/// says how it went. The status shows how many pages are done while it runs. Nothing is written
/// when `taken` says any of the files is already there: their names are the error.
fn run(task: ExportTask<'_>, taken: &dyn Fn(&str) -> bool, mut sink: impl FnMut(&str, Vec<u8>) -> Result<(), String>) -> Result<String, Vec<String>> {
    let ExportTask { src, kind, dpi, format, min_side, pages, stem, file, status, lang } = task;
    // Runs on a worker thread: messages are drawn in the UI's language.
    crate::i18n::set_current(lang);
    let total = pages.len();
    let set = |done: usize| status.set(done, total);
    if kind == ExportKind::AllImages {
        set(0);
        let out = match pdfcraft_engine::export::extract_images(&src, &pages, min_side) {
            Ok(o) => o,
            Err(e) => return Ok(crate::i18n::fmt(tl!("Export stopped: {e}"), &[("e", &e.to_string())])),
        };
        let names: Vec<String> = out
            .images
            .iter()
            .enumerate()
            .map(|(k, img)| pdfcraft_engine::export::image_file_name(&stem, img, k + 1, src.pages, out.images.len()))
            .collect();
        all_free(names.iter().cloned(), taken)?;
        for (name, img) in names.iter().zip(&out.images) {
            if let Err(e) = sink(name, img.data.clone()) {
                return Ok(crate::i18n::fmt(tl!("Export stopped: {e}"), &[("e", &e.to_string())]));
            }
        }
        let n = out.images.len();
        let mut msg = if n == 1 {
            crate::i18n::fmt(tl!("Exported 1 image"), &[])
        } else {
            crate::i18n::fmt(tl!("Exported {n} images"), &[("n", &n.to_string())])
        };
        if !out.skipped.is_empty() {
            msg.push_str(&crate::i18n::fmt(
                tl!(" ({s} not exported: {first})"),
                &[("s", &out.skipped.len().to_string()), ("first", &out.skipped[0].2)],
            ));
        }
        return Ok(msg);
    }
    // `file` is the name chosen in the Save dialog, when the export is one file.
    let page_name = |p: usize| file.clone().unwrap_or_else(|| page_file_name(&stem, p, format));
    let text_name = file.clone().unwrap_or_else(|| format!("{stem}.txt"));
    match kind {
        ExportKind::AllImages | ExportKind::Excel => {}
        ExportKind::Image => all_free(pages.iter().map(|p| page_name(*p)), taken)?,
        ExportKind::Text => all_free(std::iter::once(text_name.clone()), taken)?,
    }
    let mut ex = Exporter::from_source(src);
    Ok(match kind {
        // Handled above (all images) or in `start_export` (Excel).
        ExportKind::AllImages | ExportKind::Excel => String::new(),
        ExportKind::Image => {
            set(0);
            // Pages are drawn several at once and handed over in order: the progress counts the
            // pages written so far.
            let mut done = 0;
            let result = ex.images(&pages, dpi, format, |p, img| {
                sink(&page_name(p), img)?;
                done += 1;
                set(done);
                Ok(())
            });
            if let Err(e) = result {
                return Ok(crate::i18n::fmt(tl!("Export stopped: {e}"), &[("e", &e.to_string())]));
            }
            let mut msg = if total == 1 {
                crate::i18n::fmt(tl!("Exported 1 image"), &[])
            } else {
                crate::i18n::fmt(tl!("Exported {n} images"), &[("n", &total.to_string())])
            };
            // Pages too large for the renderer at the chosen resolution are drawn at the most it
            // allows: say so, rather than leave a smaller image unexplained.
            let lowered: Vec<f64> = pages.iter().map(|p| ex.dpi_used(*p, dpi)).filter(|used| *used < dpi.clamp(18.0, 1200.0) - 0.5).collect();
            if let Some(lowest) = lowered.iter().copied().reduce(f64::min) {
                msg.push_str(&crate::i18n::fmt(
                    tl!(" ({n} at {dpi} dpi, the largest size they can be drawn at)"),
                    &[("n", &lowered.len().to_string()), ("dpi", &format!("{}", lowest.floor()))],
                ));
            }
            msg
        }
        ExportKind::Text => {
            set(0);
            match ex.text_of(&pages).and_then(|text| sink(&text_name, text.into_bytes())) {
                Ok(()) => {
                    if total == 1 {
                        crate::i18n::fmt(tl!("Exported the text of 1 page"), &[])
                    } else {
                        crate::i18n::fmt(tl!("Exported the text of {n} pages"), &[("n", &total.to_string())])
                    }
                }
                Err(e) => crate::i18n::fmt(tl!("Export stopped: {e}"), &[("e", &e.to_string())]),
            }
        }
    })
}

/// The name an image export gives page `p` (0-based).
fn page_file_name(stem: &str, p: usize, format: ImageFormat) -> String {
    format!("{stem}_page_{}.{}", p + 1, format.extension())
}

/// The one file an export writes: the name to suggest, what the file type is called and its
/// extensions. `None` when it writes a folder of files.
#[cfg(not(target_arch = "wasm32"))]
fn single_file(task: &ExportTask_) -> Option<(String, &'static str, &'static [&'static str])> {
    match (task.kind, task.pages.as_slice()) {
        (ExportKind::Text, _) => Some((format!("{}.txt", task.stem), tl!("Text"), &["txt"])),
        (ExportKind::Image, &[page]) => {
            let extensions: &[&str] = match task.format {
                ImageFormat::Png => &["png"],
                ImageFormat::Jpeg { .. } => &["jpg", "jpeg"],
                ImageFormat::Tiff => &["tif", "tiff"],
            };
            Some((page_file_name(&task.stem, page, task.format), task.format.label(), extensions))
        }
        _ => None,
    }
}

/// The folder and file name to write for the path picked in the Save dialog. A name without one of
/// `extensions` gets the first added, so an export never takes the place of a file of another type
/// (the PDF itself, say). The flag says the name is the one picked, which the dialog has already
/// asked about replacing.
#[cfg(not(target_arch = "wasm32"))]
fn picked_file(path: &std::path::Path, extensions: &[&str]) -> Option<(PathBuf, String, bool)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let typed = path.extension().is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)));
    match extensions.first() {
        Some(first) if !typed => Some((dir, format!("{name}.{first}"), false)),
        _ => Some((dir, name, true)),
    }
}

/// Choose the starting folder for an export picker (#9214):
/// 1. the folder picked for an export of `doc_path` earlier in this run (if it still exists);
/// 2. `doc_path`'s own folder (if it exists on disk);
/// 3. `fallback` (whatever unsaved/new documents fall back to).
pub(crate) fn export_start_folder(doc_path: Option<&Path>, session_folders: &HashMap<PathBuf, PathBuf>, fallback: Option<&Path>) -> Option<PathBuf> {
    export_start_folder_with(doc_path, session_folders, fallback, Path::is_dir)
}

fn export_start_folder_with(
    doc_path: Option<&Path>,
    session_folders: &HashMap<PathBuf, PathBuf>,
    fallback: Option<&Path>,
    dir_exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(doc_path) = doc_path {
        if let Some(remembered) = session_folders.get(doc_path).filter(|d| !d.as_os_str().is_empty() && dir_exists(d)) {
            return Some(remembered.clone());
        }
        if let Some(parent) = doc_path.parent().filter(|d| !d.as_os_str().is_empty() && dir_exists(d)) {
            return Some(parent.to_path_buf());
        }
    }
    fallback.filter(|d| !d.as_os_str().is_empty() && dir_exists(d)).map(Path::to_path_buf)
}

impl PdfCraftApp {
    /// Remember `dir` as the export folder for `doc_path` for the rest of this run (never saved to prefs).
    pub(crate) fn remember_export_folder(&mut self, doc_path: PathBuf, dir: PathBuf) {
        if !dir.as_os_str().is_empty() {
            self.export_folders.insert(doc_path, dir);
        }
    }

    /// Remember `dir` for document `id` under its path now, not the one `captured` when its picker
    /// opened: the panel can be modeless (macOS) and a rename or Save As meanwhile moved the document.
    pub(crate) fn remember_export_folder_of(&mut self, id: crate::DocId, captured: Option<PathBuf>, dir: PathBuf) {
        let path = self.session.get(id).and_then(|d| d.path.as_deref().map(PathBuf::from)).or(captured);
        if let Some(path) = path {
            self.remember_export_folder(path, dir);
        }
    }

    /// Carry a document's remembered export folder to `new` after Save As or Rename. `old` is `None`
    /// for a document that had no file yet.
    pub(crate) fn move_export_folder(&mut self, old: Option<&Path>, new: PathBuf) {
        if old == Some(new.as_path()) {
            return;
        }
        // The file saved over at `new` no longer exists as itself, so its remembered folder goes too.
        match old.and_then(|old| self.export_folders.remove(old)) {
            Some(dir) => {
                self.export_folders.insert(new, dir);
            }
            None => {
                self.export_folders.remove(&new);
            }
        }
    }

    /// Start exporting the active document with the dialog's settings.
    pub(crate) fn start_export(&mut self, ctx: &egui::Context, kind: ExportKind) {
        // What's typed in a form field is part of the document (#166).
        if !self.commit_form_typing(ctx) {
            return;
        }
        let Some((view, id)) = self.active_ids() else { return };
        if !self.may_copy(id) {
            return;
        }
        let Some(doc) = self.session.get(id) else { return };
        // Excel: one workbook of the pages chosen, written through the save dialog.
        if kind == ExportKind::Excel {
            let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
            let pages = self.export_draft.range.pages(doc.info.pages.len(), self.views[view].current(), &[]);
            let folder = super::files::document_folder(doc.path.as_deref());
            let sheets = self.export_draft.sheets;
            // Scanned pages have no text until it is recognized, which waits for the file's name.
            #[cfg(not(target_arch = "wasm32"))]
            if self.ocr_draft.export_scans && self.session.scan_ocr_job_for(id, &pages, self.ocr_draft.settings()).is_some() {
                let mut request = PickRequest::save("export.office").title(tl!("Export")).filter("XLSX", &["xlsx"]).file_name(format!("{stem}.xlsx"));
                if let Some(folder) = folder {
                    request = request.default_directory(folder);
                }
                self.pick_file(request, None, move |app, ctx, picked| {
                    let Some(path) = picked.first_path() else { return };
                    let format = pdfcraft_engine::compare::OfficeFormat::Xlsx;
                    app.export_scan(ctx, id, crate::ocr_ui::ScanExport { format, path, workbook: Some((sheets, pages)) });
                });
                return;
            }
            let bytes = doc.export_xlsx(sheets, Some(&pages));
            self.save_export_file(&stem, "xlsx", folder, bytes);
            return;
        }
        let src = if kind == ExportKind::Text { doc.text_export_source() } else { doc.export_source() };
        let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
        #[cfg(not(target_arch = "wasm32"))]
        let doc_path = doc.path.as_deref().map(PathBuf::from);
        let current = self.views[view].current();
        let pages = self.export_draft.range.pages(src.pages, current, &[]);
        let dpi = self.export_draft.dpi;
        let format = self.export_draft.format;
        let min_side = self.export_draft.min_side;
        let task = ExportTask_ { src, kind, dpi, format, min_side, pages, stem, file: None, note: String::new() };
        // The web has no folder to pick: the files download.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            self.submit_export_replacing(id, task, PathBuf::new(), HashSet::new());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fallback = self.host.files().last_folder("export.folder");
            let start = export_start_folder(doc_path.as_deref(), &self.export_folders, fallback.as_deref());
            // Scanned pages have no text until it is recognized, which waits for the destination.
            let scanned = kind == ExportKind::Text
                && self.ocr_draft.export_scans
                && self.session.scan_ocr_job_for(id, &task.pages, self.ocr_draft.settings()).is_some();
            // One file is named in the Save dialog; several go into a folder under their own names.
            let Some((suggested, label, extensions)) = single_file(&task) else {
                let mut request = PickRequest::folder("export.folder").title(tl!("Choose a folder for the exported files"));
                if let Some(dir) = start {
                    request = request.directory(dir);
                }
                self.pick_first(request, None, move |app, ctx, dir| {
                    app.remember_export_folder_of(id, doc_path, dir.clone());
                    app.export_to(ctx, id, task, dir, HashSet::new(), scanned)
                });
                return;
            };
            let mut request = PickRequest::save("export.file").file_name(suggested).filter(label, extensions);
            if let Some(folder) =
                start.or_else(|| self.session.get(id).and_then(|d| d.path.as_deref()).and_then(|p| Path::new(p).parent()).map(Path::to_path_buf))
            {
                request = request.default_directory(folder);
            }
            self.pick_first(request, None, move |app, ctx, path| {
                let Some((dir, name, picked)) = picked_file(&path, extensions) else { return };
                app.remember_export_folder_of(id, doc_path, dir.clone());
                let confirmed = picked.then(|| name.clone()).into_iter().collect();
                app.export_to(ctx, id, ExportTask_ { file: Some(name), ..task }, dir, confirmed, scanned);
            });
        }
    }

    /// Runs the export whose destination is chosen, recognizing the scanned pages first if asked.
    #[cfg(not(target_arch = "wasm32"))]
    fn export_to(&mut self, ctx: &egui::Context, id: crate::DocId, task: ExportTask_, dir: PathBuf, confirmed: HashSet<String>, scanned: bool) {
        if scanned {
            self.export_scanned_text(ctx, id, TextExport { task, dir, confirmed });
        } else {
            self.submit_export_replacing(id, task, dir, confirmed);
        }
    }

    /// Submits the export of `task` into `dir` (empty on the web). Files already in `dir`, other
    /// than those in `confirmed`, are asked about before anything is written.
    pub(crate) fn submit_export_replacing(&mut self, id: crate::DocId, task: ExportTask_, dir: PathBuf, confirmed: HashSet<String>) {
        let again = task.clone();
        let ExportTask_ { src, kind, dpi, format, min_side, pages, stem, file, note } = task;
        let count = Arc::new(JobCount::default());
        let job_count = count.clone();
        let host = self.host.clone(); // PLAN: assumed `PdfCraftApp::host: Arc<Host>` (pdf-hub-w1)

        let lang = crate::i18n::current();
        let shown = file.as_ref().map_or_else(|| dir.clone(), |name| dir.join(name)).display().to_string();
        self.export_jobs.submit(id, Priority::VISIBLE, move |_| {
            let sink = |name: &str, bytes: Vec<u8>| {
                host.files().write(&dir.join(name), &bytes, WriteIntent::SaveAs).map(|_| ()).map_err(|e| format!("{name}: {e}"))
            };
            let taken = |name: &str| !confirmed.contains(name) && host.files().exists(&dir.join(name));
            match run(ExportTask { src, kind, dpi, format, min_side, pages, stem, file, status: &job_count, lang }, &taken, sink) {
                Ok(mut msg) => {
                    msg.push_str(&note);
                    ExportEnd::Said(if shown.is_empty() { msg } else { crate::i18n::fmt(tl!("{msg} to {dir}"), &[("msg", &msg), ("dir", &shown)]) })
                }
                Err(names) => ExportEnd::Taken { names, task: Box::new(again), dir, confirmed },
            }
        });
        self.export_status = Some(count);
    }

    /// Show export progress, and the result once it is done.
    pub(crate) fn poll_export(&mut self) {
        // Without lanes the owner runs the job, one per pass.
        #[cfg(target_arch = "wasm32")]
        self.export_jobs.run_inline(1);
        let Some(count) = self.export_status.clone() else { return };
        if let Some(finished) = self.export_jobs.try_recv() {
            self.export_status = None;
            notices::end_progress(self, ProgressKey::Export);
            match finished.result {
                ExportEnd::Said(message) => self.notify(message),
                ExportEnd::Taken { names, task, dir, mut confirmed } => {
                    let (id, into) = (finished.key, dir.clone());
                    confirmed.extend(names.iter().cloned());
                    self.ask_replace_files(&names, &dir, move |app, _| app.submit_export_replacing(id, *task, into, confirmed));
                }
            }
            return;
        }
        let Some((done, total)) = count.take_change() else { return };
        if total > 1 {
            let label = crate::i18n::fmt(tl!("Exporting… {d} of {t}"), &[("d", &done.to_string()), ("t", &total.to_string())]);
            notices::set_progress(self, ProgressKey::Export, ProgressNotice { label, fraction: done as f32 / total as f32, cancellable: false });
        }
    }
}

/// What the folder pick carries to the job: the export without its status and language.
#[derive(Clone)]
pub(crate) struct ExportTask_ {
    pub(crate) src: ExportSource,
    pub(crate) kind: ExportKind,
    pub(crate) dpi: f64,
    pub(crate) format: ImageFormat,
    pub(crate) min_side: u32,
    pub(crate) pages: Vec<usize>,
    pub(crate) stem: String,
    /// The name chosen for an export of one file.
    pub(crate) file: Option<String>,
    /// Added to the notice when the export is done.
    pub(crate) note: String,
}

/// A text export waiting for the text of its scanned pages, with the folder it goes to and the
/// names there it may replace.
pub struct TextExport {
    pub(crate) task: ExportTask_,
    pub(crate) dir: PathBuf,
    pub(crate) confirmed: HashSet<String>,
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::export_start_folder;

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("pdfcraft-export-folder-{tag}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create test folder");
            Self(dir)
        }

        fn subdir(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("create test subfolder");
            dir
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn doc_in_existing_folder_proposes_its_folder_over_fallback() {
        let root = TempDir::new("existing");
        let doc_dir = root.subdir("doc");
        let doc_path = doc_dir.join("report.pdf");
        let fallback = root.subdir("old_fallback");

        let chosen = export_start_folder(Some(&doc_path), &HashMap::new(), Some(&fallback));
        assert_eq!(chosen, Some(doc_dir));
    }

    #[test]
    fn session_pick_for_this_doc_wins_over_doc_folder_and_fallback() {
        let root = TempDir::new("same-doc");
        let doc_dir = root.subdir("doc");
        let doc_path = doc_dir.join("report.pdf");
        let picked = root.subdir("picked");
        let fallback = root.subdir("old_fallback");

        let mut session = HashMap::new();
        session.insert(doc_path.clone(), picked.clone());

        let chosen = export_start_folder(Some(&doc_path), &session, Some(&fallback));
        assert_eq!(chosen, Some(picked));
    }

    #[test]
    fn session_pick_for_another_doc_does_not_win() {
        let root = TempDir::new("other-doc");
        let dir_a = root.subdir("a");
        let dir_b = root.subdir("b");
        let picked_a = root.subdir("picked_a");
        let doc_a = dir_a.join("a.pdf");
        let doc_b = dir_b.join("b.pdf");

        let mut session = HashMap::new();
        session.insert(doc_a, picked_a.clone());

        let chosen = export_start_folder(Some(&doc_b), &session, Some(&picked_a));
        assert_eq!(chosen, Some(dir_b));
    }

    #[test]
    fn doc_without_path_uses_fallback() {
        let root = TempDir::new("unsaved");
        let dir_a = root.subdir("a");
        let picked_a = root.subdir("picked_a");
        let fallback = root.subdir("fallback");

        let mut session = HashMap::new();
        session.insert(dir_a.join("a.pdf"), picked_a);

        assert_eq!(export_start_folder(None, &session, Some(&fallback)), Some(fallback));
        assert_eq!(export_start_folder(None, &session, None), None);
    }

    #[test]
    fn doc_path_whose_folder_vanished_uses_fallback() {
        let root = TempDir::new("vanished");
        let vanished = root.0.join("gone");
        let doc_path = vanished.join("report.pdf");
        let fallback = root.subdir("fallback");

        assert_eq!(export_start_folder(Some(&doc_path), &HashMap::new(), Some(&fallback)), Some(fallback));
        assert_eq!(export_start_folder(Some(&doc_path), &HashMap::new(), None), None);
        // A last-used folder deleted since is no start either.
        assert_eq!(export_start_folder(Some(&doc_path), &HashMap::new(), Some(&root.0.join("deleted_fallback"))), None);
        assert_eq!(export_start_folder(None, &HashMap::new(), Some(&root.0.join("deleted_fallback"))), None);
    }

    #[test]
    fn vanished_session_pick_falls_back_to_existing_doc_folder() {
        let root = TempDir::new("vanished-pick");
        let doc_dir = root.subdir("doc");
        let doc_path = doc_dir.join("report.pdf");
        let vanished_pick = root.0.join("deleted_pick");

        let mut session = HashMap::new();
        session.insert(doc_path.clone(), vanished_pick);

        assert_eq!(export_start_folder(Some(&doc_path), &session, Some(Path::new("/unused"))), Some(doc_dir));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn move_export_folder_carries_entry_to_new_path() {
        let mut app = crate::PdfCraftApp::for_unit_tests();
        let old = PathBuf::from("/docs/a.pdf");
        let new = PathBuf::from("/docs/b.pdf");
        let picked = PathBuf::from("/exports");

        // No entry -> nothing inserted.
        app.move_export_folder(Some(&old), new.clone());
        assert!(app.export_folders.is_empty());

        // Remembered entry moves to the new path.
        app.remember_export_folder(old.clone(), picked.clone());
        app.move_export_folder(Some(&old), new.clone());
        assert_eq!(app.export_folders.get(&old), None);
        assert_eq!(app.export_folders.get(&new), Some(&picked));

        // Same path -> kept in place.
        app.move_export_folder(Some(&new), new.clone());
        assert_eq!(app.export_folders.get(&new), Some(&picked));

        // Saving a document with no entry over a file that had one drops the replaced file's entry.
        let other = PathBuf::from("/docs/c.pdf");
        app.move_export_folder(Some(&other), new.clone());
        assert_eq!(app.export_folders.get(&new), None);

        // So does saving or signing a document that had no file yet over it.
        app.remember_export_folder(new.clone(), picked.clone());
        app.move_export_folder(None, new.clone());
        assert_eq!(app.export_folders.get(&new), None);
    }
}
