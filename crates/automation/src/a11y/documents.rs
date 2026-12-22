use super::{Args, Automation, Result, ToolError, Value, child, failed, json, with_warnings, write_atomic};

/// What reading the scanned pages of two compared documents found.
#[derive(Default)]
struct ComparedScans {
    text: pdfcraft_engine::compare::ScanText,
    /// Words recognized; `None` when no page was read.
    words: Option<usize>,
    warnings: Vec<String>,
}

impl ComparedScans {
    /// `out` with the count of recognized words and what could not be read.
    fn told(&self, mut out: Value) -> Value {
        if let (Some(words), Some(map)) = (self.words, out.as_object_mut()) {
            map.insert("recognized_words".into(), json!(words));
        }
        with_warnings(out, self.warnings.clone())
    }
}

impl Automation {
    pub(crate) fn doc_export_office(&self, a: &Args) -> Result<Value> {
        let path = self.resolve(a.str("path")?, true)?;
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let format = pdfcraft_engine::compare::OfficeFormat::from_extension(&ext)
            .ok_or_else(|| ToolError::InvalidArgs(format!("unsupported extension {ext:?} (docx, xlsx, pptx, html, rtf, md or xml)")))?;
        let html_mode = a.opt_str("html_mode")?.unwrap_or("rich");
        let format = match (format, html_mode) {
            (pdfcraft_engine::compare::OfficeFormat::Html, "rich") => pdfcraft_engine::compare::OfficeFormat::Html,
            (pdfcraft_engine::compare::OfficeFormat::Html, "simple") => pdfcraft_engine::compare::OfficeFormat::HtmlSimple,
            (_, "rich") => format,
            (_, _) => return Err(ToolError::InvalidArgs("html_mode is only available for HTML exports (rich or simple)".into())),
        };
        // Excel: one sheet for the whole document (the default) or a sheet per page.
        let sheets = match (a.opt_str("sheets")?, format) {
            (None, _) => pdfcraft_engine::compare::XlsxSheets::default(),
            (Some("document"), pdfcraft_engine::compare::OfficeFormat::Xlsx) => pdfcraft_engine::compare::XlsxSheets::WholeDocument,
            (Some("page"), pdfcraft_engine::compare::OfficeFormat::Xlsx) => pdfcraft_engine::compare::XlsxSheets::PerPage,
            (Some(s), pdfcraft_engine::compare::OfficeFormat::Xlsx) => {
                return Err(ToolError::InvalidArgs(format!("unknown sheets {s:?} (document or page)")));
            }
            (Some(_), _) => return Err(ToolError::InvalidArgs("sheets applies to .xlsx only".into())),
        };
        let recognize = a.opt_bool("recognize_scans")?.unwrap_or(true);
        let id = self.doc_to_copy(a)?.id;
        // Scanned pages have no text until it is recognized: read them first, as the app does.
        let mut unread = None;
        let mut found = None;
        if recognize && let Some(job) = self.session.scan_ocr_job(id, pdfcraft_engine::ocr::OcrSettings::default()) {
            match pdfcraft_engine::ocr::recognizers(&job.settings) {
                Ok(recognizers) => found = Some(job.run(&recognizers, |_, _| true)),
                Err(why) => unread = Some(why),
            }
        }
        // Asked not to read them: the export still says their words are not in it.
        let skipped = !recognize && self.session.scan_ocr_job(id, pdfcraft_engine::ocr::OcrSettings::default()).is_some();
        let doc = self.doc_to_copy(a)?;
        let words = found.as_ref().map(|pages| pages.iter().map(|p| p.words.len()).sum::<usize>());
        let export = match &found {
            Some(found) => match format {
                pdfcraft_engine::compare::OfficeFormat::Xlsx => doc.export_xlsx_with_ocr(sheets, None, found).map_err(failed)?,
                _ => doc.export_office_with_ocr(format, found).map_err(failed)?,
            },
            None => match format {
                pdfcraft_engine::compare::OfficeFormat::Xlsx => doc.export_xlsx_checked(sheets, None),
                _ => doc.export_office_checked(format),
            },
        };
        write_atomic(&path, &export.bytes)?;
        // Text left out to keep a hostile page bounded is said, not silent (#3120).
        let truncated: Vec<usize> = export.truncated_pages.iter().map(|p| p.saturating_add(1)).collect();
        let mut out = json!({ "path": path.to_string_lossy(), "bytes": export.bytes.len(), "format": format.extension(),
            "truncated": !truncated.is_empty(), "truncated_pages": truncated });
        let mut warnings = Vec::new();
        if !export.truncated_pages.is_empty() {
            use pdfcraft_engine::compare::{MAX_FORM_DEPTH, MAX_FORM_VISITS};
            warnings.push(format!(
                "pictures past what one export may hold or decode, or forms nested more than {MAX_FORM_DEPTH} deep, or past the first {MAX_FORM_VISITS} forms of a page (forms the page draws itself count too), were left out on the pages in truncated_pages: their text and images are missing from the export, although the viewer may still show them"
            ));
        }
        if let Some(why) = unread {
            warnings.push(format!("scanned pages were not recognized, so their words are missing from the export: {why}"));
        }
        if skipped {
            warnings.push(crate::documents::SCANS_SKIPPED.to_string());
        }
        if let Some(words) = words {
            out["recognized_words"] = json!(words);
        }
        if !warnings.is_empty() {
            out["warnings"] = json!(warnings);
        }
        Ok(out)
    }

    pub(crate) fn pdfa_level(&self, a: &Args) -> Result<pdfcraft_engine::pdfa::Level> {
        let l = a.opt_str("level")?.unwrap_or("2b");
        pdfcraft_engine::pdfa::Level::from_id(l).ok_or_else(|| ToolError::InvalidArgs(format!("unknown PDF/A level {l:?} (2b or 3b)")))
    }

    pub(crate) fn pdfa_verify(&self, a: &Args) -> Result<Value> {
        let level = self.pdfa_level(a)?;
        let doc = self.doc(a)?;
        // A document that could not be read was not checked: an error, never `compliant`.
        let issues: Vec<Value> = doc
            .pdfa_verify(level)?
            .iter()
            .map(|i| json!({ "clause": i.clause, "message": i.message, "page": i.page.map(|p| p + 1), "fixable": i.fixable }))
            .collect();
        let d = doc.standards();
        Ok(json!({
            "level": level.label(),
            "compliant": issues.is_empty(),
            "issues": issues,
            "declared": { "pdfa": d.pdfa.map(|(p, c)| format!("PDF/A-{p}{}", c.to_lowercase())), "pdfua": d.pdfua, "output_intents": d.output_intents },
        }))
    }

    pub(crate) fn pdfx_verify(&self, a: &Args) -> Result<Value> {
        use pdfcraft_engine::pdfa::pdfx::Family;
        let family = match a.opt_str("version")? {
            Some(v) => Some(Family::from_id(v).ok_or_else(|| ToolError::InvalidArgs(format!("unknown PDF/X version {v:?} (x1a, x3 or x4)")))?),
            None => None,
        };
        let r = self.doc(a)?.pdfx_verify(family);
        let label = |f: Option<Family>| f.map(|f| f.label());
        let findings: Vec<Value> =
            r.findings.iter().map(|f| json!({ "rule": f.rule, "message": f.message, "page": f.page.map(|p| p + 1) })).collect();
        Ok(json!({
            "declared": { "version": r.version, "conformance": r.conformance, "family": label(r.declared) },
            "checked_against": label(r.checked),
            "no_findings": r.clean(),
            "findings": findings,
            "note": pdfcraft_engine::pdfa::pdfx::NOT_CHECKED,
        }))
    }

    pub(crate) fn print_readiness(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let limit = match a.get("ink_limit") {
            None => None,
            Some(v) => Some(v.as_f64().ok_or_else(|| ToolError::InvalidArgs("ink_limit must be a number from 100 to 400 percent".into()))?),
        };
        let min_bleed = match a.get("min_bleed_mm") {
            None => None,
            Some(v) => Some(v.as_f64().ok_or_else(|| ToolError::InvalidArgs("min_bleed_mm must be a number from 0 to 50 millimetres".into()))?),
        };
        let min_ppi = match a.get("min_ppi") {
            None => None,
            Some(v) => Some(v.as_f64().ok_or_else(|| ToolError::InvalidArgs("min_ppi must be a number from 36 to 1200 pixels per inch".into()))?),
        };
        let report = doc.print_readiness_with_options(limit, min_bleed, min_ppi).map_err(ToolError::InvalidArgs)?;
        let findings: Vec<Value> =
            report.findings.iter().map(|f| json!({ "id": f.id, "severity": f.severity, "message": f.message, "page": f.page })).collect();
        let pages: Vec<Value> = report
            .pages
            .iter()
            .map(|p| {
                json!({
                    "page": p.page,
                    "media_mm": p.media_mm,
                    "crop_mm": p.crop_mm,
                    "trim_mm": p.trim_mm,
                    "bleed_mm": p.bleed_mm,
                    "trim_set": p.trim_set,
                    "bleed_set": p.bleed_set,
                    "bleed_margin_mm": p.bleed_margin_mm,
                })
            })
            .collect();
        let images: Vec<Value> = report
            .images
            .iter()
            .map(|image| {
                json!({
                    "page": image.page,
                    "name": image.name,
                    "ppi": image.ppi,
                    "pixels": image.pixels,
                    "size_mm": image.size_mm,
                })
            })
            .collect();
        let pdfa: Vec<Value> = report
            .pdfa_issues
            .iter()
            .map(|issue| json!({ "clause": issue.clause, "message": issue.message, "page": issue.page.map(|p| p + 1) }))
            .collect();
        Ok(json!({
            "text": report.text(),
            "findings": findings,
            "pages": pages,
            "images": images,
            "output_intents": report.output_intents,
            "fonts_not_embedded": report.fonts_not_embedded,
            "pdfa_issues": pdfa,
            "resolution_unknown": report.resolution_unknown,
            "overprint": {
                "asks": report.overprint.asks(),
                "proven": report.overprint.proven(),
                "page": report.overprint.page,
                "object": report.overprint.object,
                "unwalked": report.overprint.unwalked,
            },
        }))
    }

    pub(crate) fn print_inks(&self, a: &Args) -> Result<Value> {
        let Some(list) = self.doc(a)?.inks() else {
            return Err(ToolError::Failed("the document has no object graph to read inks from".into()));
        };
        let inks: Vec<Value> = list
            .inks
            .iter()
            .map(|i| json!({ "name": i.name, "process": i.process, "alternates": i.alternates, "pages": i.pages.iter().map(|p| p + 1).collect::<Vec<_>>() }))
            .collect();
        Ok(json!({ "inks": inks, "dropped": list.dropped, "complete": list.complete }))
    }

    pub(crate) fn pdfa_convert(&mut self, a: &Args) -> Result<Value> {
        let level = self.pdfa_level(a)?;
        let id = self.doc(a)?.id;
        let mut warnings = self.apply_with_warnings(id, pdfcraft_engine::Edit::ConvertPdfA { level })?;
        let out = self.pdfa_verify(a)?;
        // Problems conversion can't fix keep the file from gaining a new identification as PDF/A
        // (#6845). One that already declared a PDF/A level keeps that identification, so the
        // warning names what it kept rather than saying the file isn't identified.
        if out["compliant"] == false {
            warnings.push(if let Some(kept) = out["declared"]["pdfa"].as_str() {
                format!("kept its earlier {kept} identification: the file still has problems conversion can't fix")
            } else {
                format!(
                    "not identified as {}: the file still has problems conversion can't fix, so conversion added no PDF/A identification",
                    level.label()
                )
            });
        }
        Ok(with_warnings(out, warnings))
    }

    pub(crate) fn action_list(&self) -> Result<Value> {
        use pdfcraft_engine::actions::{Step, builtin};
        let step_json = |s: &Step| json!({ "step": s.id(), "arg": s.arg() });
        let actions: Vec<Value> = builtin()
            .iter()
            .map(|a| json!({ "name": a.name, "description": a.description, "steps": a.steps.iter().map(step_json).collect::<Vec<_>>() }))
            .collect();
        let steps: Vec<Value> = Step::all().iter().map(|s| json!({ "step": s.id(), "label": s.label(), "takes_arg": s.arg().is_some() })).collect();
        Ok(json!({ "actions": actions, "steps": steps }))
    }

    /// The actions of the action file at `path`, inside the read root.
    fn action_file(&self, path: &str) -> Result<Vec<pdfcraft_engine::actions::Action>> {
        let src = self.resolve(path, false)?;
        let bytes = crate::read_input_bytes(&src).map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        pdfcraft_engine::actions::from_file(&bytes).map_err(ToolError::InvalidArgs)
    }

    /// `action_export`: write a built-in action, or a list of steps under a name, as an action file.
    pub(crate) fn action_export(&mut self, a: &Args) -> Result<Value> {
        use pdfcraft_engine::actions::to_file;
        let mut action = self.chosen_action(a)?;
        if let Some(name) = a.opt_str("name")? {
            action.name = name.to_string();
        }
        let bytes = to_file(std::slice::from_ref(&action));
        // What is written must be something that can be read back.
        pdfcraft_engine::actions::from_file(&bytes).map_err(ToolError::InvalidArgs)?;
        let target = self.resolve(a.str("path")?, true)?;
        let written = crate::batch::publish(&target, &bytes)?;
        Ok(json!({ "action": action.name, "output": written.to_string_lossy() }))
    }

    /// The action a call names: `file` (with `action` when it holds several), a built-in
    /// `action`, or `steps`.
    fn chosen_action(&self, a: &Args) -> Result<pdfcraft_engine::actions::Action> {
        use pdfcraft_engine::actions::{Action, Step, builtin};
        let named = a.opt_str("action")?;
        if let Some(path) = a.opt_str("file")? {
            let mut actions = self.action_file(path)?;
            let at = match named {
                Some(name) => actions.iter().position(|x| x.name.eq_ignore_ascii_case(name)),
                None => (actions.len() == 1).then_some(0),
            };
            let at = at.ok_or_else(|| ToolError::InvalidArgs("give action: the name of one of the file's actions".into()))?;
            return Ok(actions.swap_remove(at));
        }
        if let Some(name) = named {
            return builtin()
                .into_iter()
                .find(|x| x.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| ToolError::InvalidArgs(format!("no built-in action {name:?}")));
        }
        let items = a.get("steps").and_then(Value::as_array).ok_or_else(|| ToolError::InvalidArgs("give action, file or steps".into()))?;
        let steps = items
            .iter()
            .map(|it| {
                let id = it["step"].as_str().unwrap_or("");
                // `arg` left out or null is "", but one of another type is refused, not read as "".
                let it = Args(it);
                let arg = it.opt_str("arg")?.unwrap_or("");
                Step::from_id(id, arg).ok_or_else(|| ToolError::InvalidArgs(format!("unknown step {id:?}")))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Action { name: "Custom".into(), description: String::new(), steps, builtin: false })
    }

    /// `action_run`: run a named action or a list of steps on each file in `paths`, writing the
    /// results into `folder`; each file is processed in its own session that keeps this
    /// session's JavaScript preference.
    pub(crate) fn action_run(&mut self, a: &Args) -> Result<Value> {
        use pdfcraft_engine::actions::run_on;
        let mut action = self.chosen_action(a)?;
        if a.get("values").is_some() {
            let values: Vec<String> = a.strs("values")?.into_iter().map(str::to_string).collect();
            action.fill(&values).map_err(ToolError::InvalidArgs)?;
        }
        let folder = self.resolve(a.str("folder")?, true)?;
        // The files named, or every PDF directly in from_folder.
        let (mut capped, mut left_out) = (false, Vec::new());
        let paths: Vec<String> = match (a.get("paths"), a.opt_str("from_folder")?) {
            (Some(_), None) => a.strs("paths")?.into_iter().map(str::to_string).collect(),
            (None, Some(from)) => {
                let from = self.resolve(from, false)?;
                let found = pdfcraft_engine::actions::folder_inputs(&from).map_err(failed)?;
                if found.files.is_empty() && found.skipped.is_empty() {
                    return Err(ToolError::InvalidArgs("from_folder holds no PDF files".into()));
                }
                capped = found.capped;
                left_out = found.skipped;
                found.files.iter().map(|p| p.to_string_lossy().into_owned()).collect()
            }
            _ => return Err(ToolError::InvalidArgs("pass exactly one of paths or from_folder".into())),
        };
        // Each file runs in its own session; it keeps this one's JavaScript preference.
        let javascript = self.session.javascript();
        crate::paths::Written::within(&folder, |written| {
            let mut out = Vec::new();
            for p in &paths {
                let name = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "document.pdf".into());
                let result = self
                    .resolve(p, false)
                    .map_err(|e| e.to_string())
                    .and_then(|src| crate::read_input_bytes(&src).map_err(|e| e.to_string()))
                    .and_then(|bytes| run_on(&action, &name, std::sync::Arc::new(bytes), javascript, |_, _| {}));
                out.push(match result {
                    Ok(r) => {
                        let target = child(&folder, &name);
                        let target = if target.exists() {
                            let stem = std::path::Path::new(&name)
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "document".into());
                            crate::paths::unused(&folder, &stem)
                        } else {
                            Ok(target)
                        };
                        match target {
                            Ok(target) => {
                                let target = crate::batch::publish(&target, &r.bytes)?;
                                written.record(&target);
                                json!({ "path": p, "output": target.to_string_lossy(), "log": r.log })
                            }
                            // every numbered name taken is this file's failure, not the whole call's
                            Err(e) => json!({ "path": p, "error": e.to_string() }),
                        }
                    }
                    Err(e) => json!({ "path": p, "error": e }),
                });
            }
            out.extend(left_out.iter().map(|(p, why)| json!({ "path": p.to_string_lossy(), "error": why })));
            let mut result = json!({ "action": action.name, "files": out });
            if capped {
                result["capped"] = json!(true);
            }
            Ok(result)
        })
    }

    fn compare_ids(&self, a: &Args) -> Result<(pdfcraft_engine::DocId, pdfcraft_engine::DocId)> {
        let new = self.doc(a)?.id;
        let other = a.int("other")?;
        let old = u64::try_from(other)
            .ok()
            .and_then(|o| self.session.get(pdfcraft_engine::DocId(o)))
            .map(|d| d.id)
            .ok_or_else(|| ToolError::InvalidArgs(format!("no open document {other}")))?;
        Ok((old, new))
    }

    /// The optional `{prefix}_from` / `{prefix}_to` (1-based, inclusive) of document `id`; a
    /// missing end defaults to the first or last page. `None` when neither is given. Errors name
    /// the argument and show only values the caller passed.
    fn compare_range(&self, a: &Args, prefix: &str, id: pdfcraft_engine::DocId) -> Result<Option<pdfcraft_engine::compare::PageRange>> {
        let (from_key, to_key) = (format!("{prefix}_from"), format!("{prefix}_to"));
        let (from, to) = (a.opt_int(&from_key)?, a.opt_int(&to_key)?);
        if from.is_none() && to.is_none() {
            return Ok(None);
        }
        let count = self.session.get(id).map_or(0, |d| d.info.pages.len());
        let pages = if count == 1 { "page" } else { "pages" };
        let bad = |m: String| ToolError::InvalidArgs(m);
        let check = |key: &str, v: Option<i64>| -> Result<Option<usize>> {
            let Some(v) = v else { return Ok(None) };
            if v < 1 {
                return Err(bad(format!("{key} must be at least 1 (pages start at 1), not {v}")));
            }
            let p = usize::try_from(v).map_err(|_| bad(format!("{key} {v} is too large: the document has {count} {pages}")))?;
            if p > count {
                return Err(bad(format!("{key} {v} is out of range: the document has {count} {pages}")));
            }
            Ok(Some(p))
        };
        let (f, t) = (check(&from_key, from)?, check(&to_key, to)?);
        if let (Some(f), Some(t)) = (f, t)
            && f > t
        {
            return Err(bad(format!("{from_key} ({f}) is after {to_key} ({t}): the first page must not come after the last")));
        }
        Ok(Some(pdfcraft_engine::compare::PageRange { from: f.unwrap_or(1), to: t.unwrap_or(count) }))
    }

    /// The optional `kinds` of change (replaced, inserted, deleted, visual); all of them when
    /// it is left out. An empty list or an unknown name is refused, listing the names allowed.
    fn compare_kinds(a: &Args) -> Result<pdfcraft_engine::compare::ChangeKinds> {
        if a.get("kinds").is_none() {
            return Ok(pdfcraft_engine::compare::ChangeKinds::all());
        }
        pdfcraft_engine::compare::ChangeKinds::parse(&a.strs("kinds")?).map_err(|e| ToolError::InvalidArgs(e.to_string()))
    }

    /// The optional `causes` of visual regions to return (annotation, other); both when it is
    /// left out. Returns `(annotation, other)`. An empty list or an unknown name is refused,
    /// listing the names allowed.
    fn compare_causes(a: &Args) -> Result<(bool, bool)> {
        if a.get("causes").is_none() {
            return Ok((true, true));
        }
        let names = a.strs("causes")?;
        if names.is_empty() {
            return Err(ToolError::InvalidArgs("causes is empty: name at least one of annotation, other".into()));
        }
        let (mut annotation, mut other) = (false, false);
        for n in names {
            match n.trim().to_lowercase().as_str() {
                "annotation" => annotation = true,
                "other" => other = true,
                _ => {
                    let shown: String = n.chars().take(40).collect();
                    return Err(ToolError::InvalidArgs(format!("causes has an unknown name \"{shown}\": the allowed names are annotation, other")));
                }
            }
        }
        Ok((annotation, other))
    }

    /// The text recognized on the scanned pages of two documents to be compared, unless
    /// `recognize_scans` is false. Neither document changes.
    fn compare_scans(&self, a: &Args, old: pdfcraft_engine::DocId, new: pdfcraft_engine::DocId) -> Result<ComparedScans> {
        let mut scans = ComparedScans::default();
        if !a.opt_bool("recognize_scans")?.unwrap_or(true) {
            return Ok(scans);
        }
        let mut recognizers = None;
        for (id, older) in [(old, true), (new, false)] {
            let Some(job) = self.session.scan_ocr_job(id, pdfcraft_engine::ocr::OcrSettings::default()) else { continue };
            if recognizers.is_none() {
                match pdfcraft_engine::ocr::recognizers(&job.settings) {
                    Ok(loaded) => recognizers = Some(loaded),
                    Err(why) => {
                        scans.warnings.push(format!("compared without recognizing the scanned pages: {why}"));
                        return Ok(scans);
                    }
                }
            }
            let Some(loaded) = &recognizers else { continue };
            let found = job.run(loaded, |_, _| true);
            scans.words = Some(scans.words.unwrap_or(0) + found.iter().map(|p| p.words.len()).sum::<usize>());
            if older {
                scans.text.old = found;
            } else {
                scans.text.new = found;
            }
        }
        Ok(scans)
    }

    /// What `pages` comparisons report instead of reading scanned pages: a warning when there
    /// is a scanned page that the comparison would otherwise have read.
    fn compare_scans_unread(&self, a: &Args, old: pdfcraft_engine::DocId, new: pdfcraft_engine::DocId) -> Result<ComparedScans> {
        let mut scans = ComparedScans::default();
        if a.opt_bool("recognize_scans")?.unwrap_or(true)
            && [old, new].into_iter().any(|id| self.session.scan_ocr_job(id, pdfcraft_engine::ocr::OcrSettings::default()).is_some())
        {
            scans.warnings.push(
                "scanned pages are not read by text recognition with pages; use doc_from, doc_to, other_from and other_to to compare their words"
                    .into(),
            );
        }
        Ok(scans)
    }

    /// The report and Mark as comments of `pages` take neither page ranges nor `kinds`.
    fn refuse_with_pages(a: &Args, ranged: bool) -> Result<()> {
        if ranged || a.get("kinds").is_some() {
            return Err(ToolError::InvalidArgs("pages cannot be combined with doc_from, doc_to, other_from, other_to or kinds".into()));
        }
        Ok(())
    }

    /// The visual regions of the 0-based `pages` that both documents have. Each run of
    /// consecutive pages is one comparison, so no other page is rendered.
    fn compare_visual_of(
        &self,
        old: pdfcraft_engine::DocId,
        new: pdfcraft_engine::DocId,
        pages: &[usize],
    ) -> Result<(Vec<pdfcraft_engine::compare::VisualRegion>, pdfcraft_engine::compare::PageSimilarity)> {
        let count = |id| self.session.get(id).map_or(0, |d| d.info.pages.len());
        let shared = count(old).min(count(new));
        let selected: std::collections::BTreeSet<usize> = pages.iter().copied().filter(|p| *p < shared).collect();
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for p in selected {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == p => *last = p,
                _ => runs.push((p, p)),
            }
        }
        let (mut out, mut similarity) = (Vec::new(), Vec::new());
        for (first, last) in runs {
            let range = Some(pdfcraft_engine::compare::PageRange { from: first + 1, to: last + 1 });
            let (regions, scored) = self.session.compare_visual_scored_in(old, new, 72.0, range, range).map_err(failed)?;
            out.extend(regions);
            similarity.extend(scored);
        }
        Ok((out, similarity))
    }

    /// The optional 1-based `pages` to compare, 0-based; empty when the argument is left out.
    fn compare_pages_arg(&self, a: &Args) -> Result<Vec<usize>> {
        let Some(raw) = a.opt_ints("pages")? else { return Ok(Vec::new()) };
        if raw.is_empty() {
            return Err(ToolError::InvalidArgs("pages must list at least one page".into()));
        }
        let new = self.doc(a)?.id;
        let other = a.int("other")?;
        let max_pages = [new, u64::try_from(other).ok().and_then(|o| self.session.get(pdfcraft_engine::DocId(o))).map(|d| d.id).unwrap_or(new)]
            .iter()
            .filter_map(|id| self.session.get(*id))
            .map(|d| d.info.pages.len())
            .max()
            .unwrap_or(0);
        let pages = crate::json::one_based(&raw)?;
        if let Some(p) = pages.iter().find(|p| **p >= max_pages) {
            return Err(ToolError::InvalidArgs(format!(
                "page {} is out of range: the document has {total}",
                p + 1,
                total = pdfcraft_engine::counted(max_pages, "page", "pages")
            )));
        }
        Ok(pages)
    }

    pub(crate) fn doc_compare(&self, a: &Args) -> Result<Value> {
        use pdfcraft_engine::compare::Kind;
        let (old, new) = self.compare_ids(a)?;
        let pages = self.compare_pages_arg(a)?;
        let (old_range, new_range) = (self.compare_range(a, "other", old)?, self.compare_range(a, "doc", new)?);
        let kinds = Self::compare_kinds(a)?;
        let (want_annotation, want_other) = Self::compare_causes(a)?;
        let options = pdfcraft_engine::compare::WordOptions {
            ignore_case: a.opt_bool("ignore_case")?.unwrap_or(false),
            ignore_punctuation: a.opt_bool("ignore_punctuation")?.unwrap_or(false),
        };
        if !pages.is_empty() && (old_range.is_some() || new_range.is_some() || options != Default::default()) {
            return Err(ToolError::InvalidArgs(
                "pages cannot be combined with doc_from, doc_to, other_from, other_to, ignore_case or ignore_punctuation".into(),
            ));
        }
        let (scans, full) = if pages.is_empty() {
            let scans = self.compare_scans(a, old, new)?;
            let full = self.session.compare_in_scans(old, new, old_range, new_range, options, &scans.text).map_err(failed)?;
            (scans, full)
        } else {
            (self.compare_scans_unread(a, old, new)?, self.session.compare_pages(old, new, &pages).map_err(failed)?)
        };
        let hidden = |k: Kind| if kinds.wants(k) { 0 } else { full.count(k) };
        let hidden_counts = json!({ "replaced": hidden(Kind::Replaced), "inserted": hidden(Kind::Inserted), "deleted": hidden(Kind::Deleted) });
        let identical = full.identical();
        let c = kinds.filter(full);
        let limit = a.opt_int("limit")?.unwrap_or(500).max(1) as usize;
        let r2 = |r: &[f64; 4]| r.map(|v| (v * 100.0).round() / 100.0);
        let side =
            |s: &pdfcraft_engine::compare::Side| json!({ "text": s.text, "page": s.page + 1, "rects": s.rects.iter().map(r2).collect::<Vec<_>>() });
        let list: Vec<Value> = c
            .changes
            .iter()
            .take(limit)
            .map(|ch| json!({ "kind": ch.kind.label().to_lowercase(), "old": side(&ch.old), "new": side(&ch.new) }))
            .collect();
        let mut hidden_visual = 0usize;
        let mut similarity: Vec<Value> = Vec::new();
        let visual: Vec<Value> = if a.opt_bool("visual")?.unwrap_or(false) && kinds.visual {
            // Pages of the ranges are paired by position (old from + k with new from + k).
            let ranged = old_range.is_some() || new_range.is_some();
            let (regions, scored) = if pages.is_empty() {
                self.session.compare_visual_scored_in(old, new, 72.0, old_range, new_range).map_err(failed)?
            } else {
                self.compare_visual_of(old, new, &pages)?
            };
            similarity =
                scored.into_iter().map(|(p, ssim)| json!({ "page": p + 1, "ssim": ssim.map(|v| (v * 10_000.0).round() / 10_000.0) })).collect();
            regions
                .iter()
                .filter(|v| {
                    let keep = if v.cause.label() == "annotation" { want_annotation } else { want_other };
                    hidden_visual += usize::from(!keep);
                    keep
                })
                .map(|v| {
                    let (o, p, r, cause) = (v.old_page, v.page, r2(&v.rect), v.cause.label());
                    let mut region = if ranged {
                        json!({ "page": p + 1, "old_page": o + 1, "rect": r, "cause": cause })
                    } else {
                        json!({ "page": p + 1, "rect": r, "cause": cause })
                    };
                    // Said only where the older page places the region elsewhere (another size,
                    // rotation or boxes).
                    let old_r = r2(&v.old_rect);
                    if let Some(map) = region.as_object_mut()
                        && old_r != r
                    {
                        map.insert("old_rect".into(), json!(old_r));
                    }
                    region
                })
                .collect()
        } else {
            Vec::new()
        };
        let out = json!({
            "visual": visual,
            "similarity": similarity,
            "kinds": kinds.names(),
            "hidden": hidden_counts,
            "hidden_visual": hidden_visual,
            "identical": identical,
            "replaced": c.count(Kind::Replaced),
            "inserted": c.count(Kind::Inserted),
            "deleted": c.count(Kind::Deleted),
            "old_words": c.old_words,
            "new_words": c.new_words,
            "changes": list,
        });
        Ok(scans.told(out))
    }

    pub(crate) fn doc_compare_report(&self, a: &Args) -> Result<Value> {
        let (old, new) = self.compare_ids(a)?;
        let pages = self.compare_pages_arg(a)?;
        let (old_range, new_range) = (self.compare_range(a, "other", old)?, self.compare_range(a, "doc", new)?);
        let kinds = Self::compare_kinds(a)?;
        let (scans, bytes) = if pages.is_empty() {
            let scans = self.compare_scans(a, old, new)?;
            let options = pdfcraft_engine::compare::WordOptions::default();
            let bytes = self.session.compare_report_in_scans(old, new, (old_range, new_range), kinds, options, &scans.text).map_err(failed)?;
            (scans, bytes)
        } else {
            Self::refuse_with_pages(a, old_range.is_some() || new_range.is_some())?;
            (self.compare_scans_unread(a, old, new)?, self.session.compare_report_of(old, new, &pages).map_err(failed)?)
        };
        let path = self.resolve(a.str("path")?, true)?;
        write_atomic(&path, &bytes)?;
        Ok(scans.told(json!({ "path": path.to_string_lossy(), "bytes": bytes.len() })))
    }

    pub(crate) fn doc_compare_mark(&mut self, a: &Args) -> Result<Value> {
        let (old, new) = self.compare_ids(a)?;
        let pages = self.compare_pages_arg(a)?;
        let (old_range, new_range) = (self.compare_range(a, "other", old)?, self.compare_range(a, "doc", new)?);
        let kinds = Self::compare_kinds(a)?;
        if pages.is_empty() {
            let scans = self.compare_scans(a, old, new)?;
            let options = pdfcraft_engine::compare::WordOptions::default();
            let (n, out) = self
                .session
                .with_own_js_output(new, |s| s.mark_differences_in_scans(old, new, (old_range, new_range), kinds, options, &scans.text))
                .map_err(failed)?;
            return Ok(with_warnings(scans.told(json!({ "comments": n })), out.errors));
        }
        Self::refuse_with_pages(a, old_range.is_some() || new_range.is_some())?;
        let scans = self.compare_scans_unread(a, old, new)?;
        // Mark one page at a time so words that repeat on an earlier page cannot be
        // mistaken for the changed words on the page the diff actually touches.
        let mut total = 0usize;
        let mut all_errors: Vec<String> = Vec::new();
        for page in pages {
            let (n, out) = self.session.with_own_js_output(new, |s| s.mark_differences_of(old, new, &[page])).map_err(failed)?;
            total += n;
            all_errors.extend(out.errors);
        }
        Ok(with_warnings(scans.told(json!({ "comments": total })), all_errors))
    }
}
