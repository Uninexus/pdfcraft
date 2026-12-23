//! Action Wizard: named sequences of steps run over files (Acrobat's guided actions), the
//! built-in actions, and running an action over many files (batch processing).

use std::sync::Arc;

use crate::{DocId, Edit, EditError, Session};

/// One step of an action.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Scan & OCR ▸ Recognize text (pages without text).
    RecognizeText,
    /// Reduce file size.
    ReduceFileSize,
    /// Remove hidden information (every category).
    RemoveHiddenInformation,
    /// Sanitize document.
    Sanitize,
    FlattenComments,
    FlattenFields,
    /// Add a text watermark (diagonal, 50% opaque).
    AddWatermark(String),
    /// Add a footer with this centre text (tokens such as `<<Page 1 of n>>` work).
    AddFooter(String),
    /// Add a header with this centre text.
    AddHeader(String),
    /// Set the document title.
    SetTitle(String),
    /// Prepare a form: detect fields.
    DetectFormFields,
    /// Run a JavaScript (console context).
    RunJavaScript(String),
    /// Convert to PDF/A-2b. The file fails if what is written does not pass PdfCraft's checks.
    SaveAsPdfA,
    /// Text for the person running the action, shown before it starts; it changes no file.
    Instruction(String),
}

/// The level [`Step::SaveAsPdfA`] converts to.
const ARCHIVE_LEVEL: pdfcraft_preflight::Level = pdfcraft_preflight::Level::A2b;

impl Step {
    /// Every step, with an empty argument where it takes one (for the step picker).
    pub fn all() -> Vec<Step> {
        vec![
            Step::RecognizeText,
            Step::ReduceFileSize,
            Step::RemoveHiddenInformation,
            Step::Sanitize,
            Step::FlattenComments,
            Step::FlattenFields,
            Step::AddWatermark(String::new()),
            Step::AddHeader(String::new()),
            Step::AddFooter(String::new()),
            Step::SetTitle(String::new()),
            Step::DetectFormFields,
            Step::RunJavaScript(String::new()),
            Step::SaveAsPdfA,
            Step::Instruction(String::new()),
        ]
    }

    /// A stable id (agents, saved actions).
    pub fn id(&self) -> &'static str {
        match self {
            Step::RecognizeText => "recognize_text",
            Step::ReduceFileSize => "reduce_file_size",
            Step::RemoveHiddenInformation => "remove_hidden_information",
            Step::Sanitize => "sanitize",
            Step::FlattenComments => "flatten_comments",
            Step::FlattenFields => "flatten_fields",
            Step::AddWatermark(_) => "add_watermark",
            Step::AddHeader(_) => "add_header",
            Step::AddFooter(_) => "add_footer",
            Step::SetTitle(_) => "set_title",
            Step::DetectFormFields => "detect_form_fields",
            Step::RunJavaScript(_) => "run_javascript",
            Step::SaveAsPdfA => "save_as_pdfa",
            Step::Instruction(_) => "instruction",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Step::RecognizeText => "Recognize text",
            Step::ReduceFileSize => "Reduce file size",
            Step::RemoveHiddenInformation => "Remove hidden information",
            Step::Sanitize => "Sanitize document",
            Step::FlattenComments => "Flatten comments",
            Step::FlattenFields => "Flatten form fields",
            Step::AddWatermark(_) => "Add watermark",
            Step::AddHeader(_) => "Add header",
            Step::AddFooter(_) => "Add footer",
            Step::SetTitle(_) => "Set document title",
            Step::DetectFormFields => "Detect form fields",
            Step::RunJavaScript(_) => "Run a JavaScript",
            Step::SaveAsPdfA => "Save as PDF/A-2b",
            Step::Instruction(_) => "Show instructions",
        }
    }

    /// The step's text argument, if it takes one.
    pub fn arg(&self) -> Option<&str> {
        match self {
            Step::AddWatermark(s) | Step::AddHeader(s) | Step::AddFooter(s) | Step::SetTitle(s) | Step::RunJavaScript(s) | Step::Instruction(s) => {
                Some(s)
            }
            _ => None,
        }
    }

    pub fn arg_mut(&mut self) -> Option<&mut String> {
        match self {
            Step::AddWatermark(s) | Step::AddHeader(s) | Step::AddFooter(s) | Step::SetTitle(s) | Step::RunJavaScript(s) | Step::Instruction(s) => {
                Some(s)
            }
            _ => None,
        }
    }

    /// Build a step from its id and argument.
    pub fn from_id(id: &str, arg: &str) -> Option<Step> {
        let mut s = Step::all().into_iter().find(|s| s.id() == id)?;
        if let Some(a) = s.arg_mut() {
            *a = arg.to_string();
        }
        Some(s)
    }
}

/// A named action.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub description: String,
    pub steps: Vec<Step>,
    /// One of PdfCraft's own actions (can't be edited or deleted).
    pub builtin: bool,
}

impl Action {
    /// The positions of the steps whose argument is left blank: it is asked for when the action
    /// starts.
    pub fn asks(&self) -> Vec<usize> {
        let blank = |s: &Step| !matches!(s, Step::Instruction(_)) && s.arg().is_some_and(str::is_empty);
        self.steps.iter().enumerate().filter(|(_, s)| blank(s)).map(|(i, _)| i).collect()
    }

    /// Give the blank arguments their values, in step order; there must be one for each.
    pub fn fill(&mut self, values: &[String]) -> Result<(), String> {
        let asks = self.asks();
        if asks.len() != values.len() {
            return Err(format!("the action asks for {} value(s), {} given", asks.len(), values.len()));
        }
        for (at, value) in asks.into_iter().zip(values) {
            if let Some(arg) = self.steps.get_mut(at).and_then(Step::arg_mut) {
                arg.clone_from(value);
            }
        }
        Ok(())
    }
}

/// The built-in actions.
pub fn builtin() -> Vec<Action> {
    let a = |name: &str, description: &str, steps: Vec<Step>| Action { name: name.into(), description: description.into(), steps, builtin: true };
    vec![
        a(
            "Prepare for Distribution",
            "Remove hidden information and flatten comments and form fields, so recipients see only the pages.",
            vec![Step::RemoveHiddenInformation, Step::FlattenComments, Step::FlattenFields],
        ),
        a("Optimize Scanned Documents", "Make scans searchable, then make them smaller.", vec![Step::RecognizeText, Step::ReduceFileSize]),
        a("Add Page Numbers", "Number every page in the footer.", vec![Step::AddFooter("Page <<1>> of <<n>>".into())]),
        a("Mark as Confidential", "A diagonal CONFIDENTIAL watermark on every page.", vec![Step::AddWatermark("CONFIDENTIAL".into())]),
        a("Sanitize Documents", "Remove hidden information, metadata, scripts and embedded content, and rewrite the files.", vec![Step::Sanitize]),
        a("Archive Documents", "Make scans searchable, then convert to PDF/A-2b for long-term keeping.", vec![Step::RecognizeText, Step::SaveAsPdfA]),
    ]
}

/// The most an action file may weigh, and the most actions and steps read from one.
pub const MAX_ACTION_FILE_BYTES: usize = 256 << 10;
const MAX_FILE_ACTIONS: usize = 100;
const MAX_FILE_STEPS: usize = 100;
const MAX_NAME_CHARS: usize = 200;

/// Actions as an action file (JSON: `[{name, description, steps: [[id, arg], …]}]`).
pub fn to_file(actions: &[Action]) -> Vec<u8> {
    let list: Vec<serde_json::Value> = actions
        .iter()
        .map(|a| {
            let steps: Vec<serde_json::Value> = a.steps.iter().map(|s| serde_json::json!([s.id(), s.arg().unwrap_or("")])).collect();
            serde_json::json!({ "name": a.name, "description": a.description, "steps": steps })
        })
        .collect();
    format!("{:#}\n", serde_json::Value::Array(list)).into_bytes()
}

/// Read an action file. The whole file is refused if any part can't be used: an action that
/// quietly lost a step would not do what its name says.
pub fn from_file(bytes: &[u8]) -> Result<Vec<Action>, String> {
    if bytes.len() > MAX_ACTION_FILE_BYTES {
        return Err(format!("an action file may be at most {} KiB", MAX_ACTION_FILE_BYTES >> 10));
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("not an action file: {e}"))?;
    let list = value.as_array().filter(|l| !l.is_empty()).ok_or("not an action file: it lists no actions")?;
    if list.len() > MAX_FILE_ACTIONS {
        return Err(format!("an action file may hold at most {MAX_FILE_ACTIONS} actions"));
    }
    list.iter().map(read_action).collect()
}

fn read_action(a: &serde_json::Value) -> Result<Action, String> {
    let name = a["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("an action has no name")?;
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("an action name may be at most {MAX_NAME_CHARS} characters"));
    }
    let steps = a["steps"].as_array().filter(|s| !s.is_empty()).ok_or_else(|| format!("{name}: it has no steps"))?;
    if steps.len() > MAX_FILE_STEPS {
        return Err(format!("{name}: an action may have at most {MAX_FILE_STEPS} steps"));
    }
    let steps = steps
        .iter()
        .map(|s| {
            let id = s[0].as_str().unwrap_or("");
            let arg = s[1].as_str().ok_or_else(|| format!("{name}: a step's argument isn't text"))?;
            Step::from_id(id, arg).ok_or_else(|| format!("{name}: unknown step {id:?}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Action { name: name.to_string(), description: a["description"].as_str().unwrap_or("").to_string(), steps, builtin: false })
}

/// `wanted`, or `wanted 2`, `wanted 3`…, whichever is first not in `taken`.
pub fn free_name(wanted: &str, taken: &[String]) -> String {
    let free = |n: &str| !taken.iter().any(|t| t == n);
    if free(wanted) {
        return wanted.to_string();
    }
    (2..=taken.len().saturating_add(2)).map(|k| format!("{wanted} {k}")).find(|n| free(n)).unwrap_or_else(|| wanted.to_string())
}

/// What running an action on one file did.
#[derive(Clone, Debug, PartialEq)]
pub struct FileResult {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    /// One line per step.
    pub log: Vec<String>,
}

/// What an action's log says of the images a Reduce File Size step left, if there are any.
fn images_refused_note(images: usize) -> Option<String> {
    (images > 0).then(|| format!("Reduce file size: {images} image(s) stayed as they were, past what one run may decode"))
}

/// Apply one action step to document `id`, adding what it did to `log`; returns the new
/// document when the step replaced it.
fn apply_step(s: &mut Session, id: DocId, step: &Step, log: &mut Vec<String>) -> Result<Option<DocId>, EditError> {
    let pages = s.get(id).map_or(0, |d| d.info.pages.len());
    let all: Vec<usize> = (0..pages).collect();
    let edit = match step {
        Step::RecognizeText => {
            let found = s.recognize_text(id, &[], crate::ocr::OcrSettings::default()).map_err(EditError::Invalid)?;
            let words = found.iter().map(|p| p.words.len()).sum::<usize>();
            log.push(format!("Recognize text: {}", crate::counted(words, "word", "words")));
            return Ok(None);
        }
        Step::ReduceFileSize => {
            // The step always goes on with the copy, so it is always checked.
            let (bytes, report, check) = s.optimized_candidate(id, &crate::optimize::Settings::default(), &[])?;
            check.check(&bytes, crate::CopyOf::Reduce)?;
            let before = s.get(id).map_or(0, |d| d.bytes.len());
            log.push(format!("Reduce file size: {} → {} bytes", before, bytes.len()));
            log.extend(images_refused_note(report.optimize.images_refused));
            let name = s.get(id).map(|d| d.name.clone()).unwrap_or_default();
            s.close(id);
            let new = s.open(name, None, bytes, None).map_err(|e| EditError::Reopen(e.to_string()))?;
            return Ok(Some(new));
        }
        Step::RemoveHiddenInformation => Edit::RemoveHidden { which: crate::HIDDEN.to_vec() },
        Step::Sanitize => Edit::Sanitize,
        Step::FlattenComments => Edit::Flatten { comments: true, fields: false },
        Step::FlattenFields => Edit::Flatten { comments: false, fields: true },
        Step::AddWatermark(t) => {
            Edit::AddWatermark { pages: all, settings: crate::Watermark { text: t.clone(), ..Default::default() }, replace: false, file: None }
        }
        Step::AddHeader(t) | Step::AddFooter(t) => {
            let mut settings = crate::HeaderFooter::default();
            settings.text[if matches!(step, Step::AddHeader(_)) { 1 } else { 4 }] = t.clone();
            Edit::AddHeaderFooter { pages: all, settings, replace: false }
        }
        Step::SetTitle(t) => Edit::SetInfo { key: "Title".into(), value: t.clone() },
        Step::SaveAsPdfA => Edit::ConvertPdfA { level: ARCHIVE_LEVEL },
        // For the person, not the file.
        Step::Instruction(_) => return Ok(None),
        Step::DetectFormFields => {
            let n = s.auto_detect_fields(id, &[])?.len();
            log.push(format!("Detect form fields: {n}"));
            return Ok(None);
        }
        Step::RunJavaScript(js) => {
            let o = s.run_javascript(id, js, None)?;
            // A script that runs and throws comes back as an outcome with an error. Like any other failed
            // step it fails the file, so nothing is published for a half-done action.
            if let Some(e) = o.error {
                return Err(EditError::Invalid(e));
            }
            log.push("Run a JavaScript".into());
            return Ok(None);
        }
    };
    // A step that finds nothing to do is not a failure. Any other error fails the file, so nothing is
    // published for it: the file would otherwise be passed on without the step it was asked to apply.
    let removes = matches!(step, Step::RemoveHiddenInformation | Step::Sanitize);
    match s.apply(id, edit) {
        Ok(()) => log.push(step.label().to_string()),
        Err(EditError::Redact(pdfcraft_redact::RedactError::NothingToApply)) if removes => log.push(format!("{}: nothing to remove", step.label())),
        Err(EditError::Redact(pdfcraft_redact::RedactError::NothingToApply)) => log.push(format!("{}: nothing to do", step.label())),
        Err(e) => return Err(e),
    }
    Ok(None)
}

/// The PDFs an action takes from a folder.
#[derive(Clone, Debug, Default)]
pub struct FolderInputs {
    /// The PDFs directly in the folder (not in its sub-folders; links are not followed).
    pub files: Vec<std::path::PathBuf>,
    /// Entries left out, each with why.
    pub skipped: Vec<(std::path::PathBuf, String)>,
    /// The folder held more than one run takes: some were never looked at.
    pub capped: bool,
}

/// What an action run on `folder` would read.
pub fn folder_inputs(folder: &std::path::Path) -> Result<FolderInputs, String> {
    use crate::folder_search::{MAX_FILES, Options, list_pdfs};
    let mut options = Options::new("-");
    options.recursive = false;
    let listing = list_pdfs(folder, &options, &|| false)?;
    let capped = listing.capped || listing.files.len() > MAX_FILES;
    let mut skipped: Vec<_> = listing.skipped.into_iter().map(|(path, why)| (path, why.english())).collect();
    skipped.extend(listing.unlistable);
    Ok(FolderInputs { files: listing.files.into_iter().take(MAX_FILES).collect(), skipped, capped })
}

/// Run `action` on one file. `javascript` is the caller's [`Session::javascript`] preference:
/// when off, neither open-time scripts nor "Run a JavaScript" steps run. `progress(step, steps)`
/// is called before each step.
pub fn run_on(
    action: &Action,
    name: &str,
    bytes: Arc<Vec<u8>>,
    javascript: bool,
    mut progress: impl FnMut(usize, usize),
) -> Result<FileResult, String> {
    let mut s = Session::new();
    // Before the open: open-time (XFA) scripts read it there.
    s.set_javascript(javascript);
    let mut id = s.open(name, None, bytes, None).map_err(|e| e.to_string())?;
    if let Some(why) = s.get(id).and_then(|d| d.read_only_reason.clone()) {
        return Err(why);
    }
    let mut log = Vec::new();
    for (i, step) in action.steps.iter().enumerate() {
        progress(i, action.steps.len());
        if let Some(new) = apply_step(&mut s, id, step, &mut log).map_err(|e| format!("{}: {e}", step.label()))? {
            id = new;
        }
    }
    let d = s.get(id).ok_or("the document was lost")?;
    // A signed file keeps its signatures: incremental. Otherwise a clean full rewrite.
    let bytes = if d.is_signed() { s.save_bytes(id) } else { s.save_full_bytes(id) }.map_err(|e| e.to_string())?;
    if action.steps.contains(&Step::SaveAsPdfA) {
        check_archived(name, bytes.clone()).map_err(|e| format!("{}: {e}", Step::SaveAsPdfA.label()))?;
    }
    Ok(FileResult { name: name.to_string(), bytes, log })
}

/// A combined file after Combine's options, and what they did.
#[derive(Clone, Debug)]
pub struct CombinedFinish {
    pub bytes: Arc<Vec<u8>>,
    /// Reduce File Size made it smaller (false when not asked, or when it would not have).
    pub reduced: bool,
    /// Asked for PDF/A-2b: `Ok` when the bytes are it, else why they were left as they were.
    pub pdfa: Option<Result<(), String>>,
}

/// Apply Combine's options to a freshly combined file. Nothing here fails the combining: an
/// option that can't be done leaves the file as it was and says so.
pub fn finish_combined(name: &str, bytes: Arc<Vec<u8>>, reduce: bool, pdfa: bool) -> CombinedFinish {
    let one = |step: Step, bytes: Arc<Vec<u8>>| {
        let action = Action { name: String::new(), description: String::new(), steps: vec![step], builtin: false };
        run_on(&action, name, bytes, false, |_, _| {}).map(|r| r.bytes)
    };
    let mut done = CombinedFinish { bytes, reduced: false, pdfa: None };
    if reduce
        && let Ok(smaller) = one(Step::ReduceFileSize, done.bytes.clone())
        && smaller.len() < done.bytes.len()
    {
        (done.bytes, done.reduced) = (smaller, true);
    }
    if pdfa {
        // Last: a later rewrite could leave it not conforming.
        done.pdfa = Some(one(Step::SaveAsPdfA, done.bytes.clone()).map(|converted| done.bytes = converted));
    }
    done
}

/// Check the bytes that would be written, not the document in memory: a later step, or the
/// incremental save a signed file gets, can leave a conversion not conforming.
fn check_archived(name: &str, bytes: Arc<Vec<u8>>) -> Result<(), String> {
    let mut s = Session::new();
    let id = s.open(name, None, bytes, None).map_err(|e| e.to_string())?;
    let issues = s.get(id).ok_or("the document was lost")?.pdfa_verify(ARCHIVE_LEVEL).map_err(|e| e.to_string())?;
    if issues.is_empty() {
        return Ok(());
    }
    // A file that can't conform carries no PDF/A identification (the conversion takes it back), so that is among
    // the problems whenever any other is; the first few are named so the cause is not hidden behind it.
    let named: Vec<&str> = issues.iter().take(3).map(|i| i.message.as_str()).collect();
    Err(format!("{} problem(s) remain for {}: {}", issues.len(), ARCHIVE_LEVEL.label(), named.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::images_refused_note;

    /// A log line only for images that stayed, saying how many.
    #[test]
    fn the_log_says_when_images_stayed_as_they_were() {
        assert_eq!(images_refused_note(0), None);
        assert!(images_refused_note(1).is_some_and(|note| note.contains("1 image(s)")));
        assert!(images_refused_note(3).is_some_and(|note| note.contains("3 image(s)")));
    }
}
