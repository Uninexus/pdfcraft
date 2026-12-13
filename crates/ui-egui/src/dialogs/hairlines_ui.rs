//! Print production ▸ Fix hairlines: lines narrower than a width on the page become a chosen
//! width; Type 3 glyphs and pattern strokes on request; the pages. Fix says how many strokes
//! changed, and refuses nothing: a document with no hairlines is told so.

use std::sync::Arc;

use pdfcraft_engine::hairlines_job::HairlinesDone;
use pdfcraft_engine::{DocId, EditError, Hairlines};

use craft::pages::PageRange;
use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::ui::contract::Bind;
use craft::ui::dialog::dialog_id;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;

use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};
use crate::pageboxes::unit_kind;
use crate::units::Unit;
use crate::workflows::job_count::JobCount;

/// The dialog's key.
const KEY: &str = "prepress.hairlines";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct HairlinesDraft {
    /// Both widths in points (shown in the preferences' unit).
    pub settings: Hairlines,
    pub range: PageRange,
}

/// A running fix: the count the job and the progress card share.
pub struct HairlinesRun {
    progress: Arc<JobCount>,
}

impl HairlinesDraft {
    /// Puts the values into the dialog's rows, the widths in the unit of `per_point` units per point.
    fn write(&self, f: &mut DialogFields, per_point: f64) {
        let s = &self.settings;
        f.set("narrower", s.narrower_than * per_point);
        f.set("width", s.width * per_point);
        f.set("type3", s.type3);
        f.set("patterns", s.patterns);
        f.set("range", PageRangeOptions::field_value(&self.range));
    }

    /// Takes the dialog's values.
    fn read(&mut self, f: &DialogFields, per_point: f64) {
        let s = &mut self.settings;
        if let Some(v) = f.number("narrower") {
            s.narrower_than = v / per_point;
        }
        if let Some(v) = f.number("width") {
            s.width = v / per_point;
        }
        s.type3 = f.bool("type3").unwrap_or(s.type3);
        s.patterns = f.bool("patterns").unwrap_or(s.patterns);
        if let Some(range) = PageRangeOptions::value(f, "range") {
            self.range = range;
        }
    }
}

/// The rows of the dialog for a document of `count` pages with `current` on screen, the widths in `unit`.
fn params(count: usize, current: usize, unit: Unit) -> Vec<Param> {
    let k = unit.per_point();
    let decimals = unit.decimals().max(3) as u32;
    let width = |key: &str, label: &'static str| {
        Param::number(key, label, 0.0, 0.001 * k, decimals).bounds(Some(0.0), Some(Hairlines::MAX_POINTS * k)).unit(unit_kind(unit))
    };
    vec![
        width("narrower", tl!("Narrower than")),
        width("width", tl!("New width")),
        Param::read_only_text("narrower_note", "", tl!("Zero-width lines always count as narrower.")).full_width(),
        Param::new("type3", tl!("Type 3 font glyphs"), ParamKind::bool(false)),
        Param::new("patterns", tl!("Pattern strokes"), ParamKind::bool(false)),
        Param::read_only_text("also_note", "", tl!("Lines drawn inside Type 3 glyphs and tiling patterns; off by default.")).full_width(),
        PageRangeOptions::param("range", tl!("Pages"), count, current, PageRangeChoices::CurrentFromTo),
    ]
}

impl PdfCraftApp {
    /// Opens Fix Hairlines over the active document.
    pub(crate) fn open_fix_hairlines(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(0, |d| d.info.pages.len());
        let current = self.views[i].current();
        let unit = self.units;
        let mut fields = DialogFields::new();
        self.hairlines_draft.write(&mut fields, unit.per_point());
        let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
            let pages = PageRangeOptions::value(fields, "range").unwrap_or_default().pages(count, current, &[]);
            let ready = !pages.is_empty() && fields.number("width").is_some_and(|w| w > 0.0);
            ParamDialog::new(KEY, tl!("Fix hairlines"), params(count, current, unit))
                .shaped(|dialog| dialog.roomy(true))
                .values(Bind::bound(fields))
                .ok_label(Label::from(tl!("Fix")))
                .ok_enabled(ready)
        });
        crate::dialogs::host::open(self, dialog);
    }

    /// Fixes the hairlines when the dialog was answered with OK.
    pub(crate) fn fix_hairlines_pass(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(KEY)) else { return };
        let Some(result) = answer.ok() else { return };
        let per_point = self.units.per_point();
        self.hairlines_draft.read(&result.fields, per_point);
        self.fix_hairlines(ctx);
    }

    /// Fix, in the background: a page of heavy artwork can take many seconds.
    pub(crate) fn fix_hairlines(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        if self.hairlines_run.is_some() {
            self.notify_tr("Hairlines are already being fixed");
            return;
        }
        // What's typed in a form field is part of the document (#166).
        if !self.commit_form_typing(ctx) {
            return;
        }
        let count = self.session.get(id).map(|d| d.info.pages.len()).unwrap_or(0);
        let pages = self.hairlines_draft.range.pages(count, self.views[i].current(), &[]);
        let settings = self.hairlines_draft.settings.clone();
        let total = pages.len();
        let job = match self.session.fix_hairlines_job(id, pages, settings) {
            Ok(Some(job)) => job,
            Ok(None) => return,
            Err(e) => return self.notify(e.to_string()),
        };
        let progress = Arc::new(JobCount::default());
        progress.set(0, total);
        let (count, wake) = (progress.clone(), self.wake.clone());
        self.hairlines_jobs.submit(id, Default::default(), move |_| {
            pdfcraft_engine::guard(|| {
                job.run(|done, total| {
                    // Asked often inside a page: the app is woken only when the count moves.
                    if count.read() != (done, total) {
                        count.set(done, total);
                        wake.wake();
                    }
                    !count.cancelled()
                })
            })
            .unwrap_or_else(|message| Err(EditError::Invalid(message)))
        });
        self.hairlines_run = Some(HairlinesRun { progress });
        self.post_hairlines_progress();
    }

    /// Stop a running fix (nothing changes).
    pub(crate) fn cancel_hairlines(&mut self) {
        let Some(run) = &self.hairlines_run else { return };
        run.progress.cancel();
        self.post_hairlines_progress();
    }

    /// Shows the run's progress card.
    fn post_hairlines_progress(&mut self) {
        let Some(run) = &self.hairlines_run else { return };
        let (done, total) = run.progress.read();
        let cancelling = run.progress.cancelled();
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else {
            crate::i18n::fmt(
                tl!("Fixing hairlines… page {d} of {t}"),
                &[("d", &(done + 1).min(total.max(1)).to_string()), ("t", &total.max(1).to_string())],
            )
        };
        let fraction = if total == 0 { 1.0 } else { done.min(total) as f32 / total as f32 };
        notices::set_progress(self, ProgressKey::Hairlines, ProgressNotice { label, fraction, cancellable: !cancelling });
    }

    /// Show progress; apply the result once the job is done.
    pub(crate) fn poll_hairlines(&mut self) {
        let Some(run) = self.hairlines_run.as_ref() else { return };
        let progress = run.progress.clone();
        let Some(finished) = self.hairlines_jobs.try_recv() else {
            if progress.take_change().is_some() {
                self.post_hairlines_progress();
            }
            return;
        };
        notices::end_progress(self, ProgressKey::Hairlines);
        self.hairlines_run = None;
        // Cancel pressed after the last look still counts.
        let result = if progress.cancelled() { Err(EditError::Cancelled) } else { finished.result };
        self.land_hairlines(finished.key, result);
    }

    /// Applies a finished run to `doc` as one undoable step and says what it did.
    fn land_hairlines(&mut self, doc: DocId, result: Result<HairlinesDone, EditError>) {
        match result.and_then(|done| self.session.apply_fix_hairlines(doc, done)) {
            Ok(found) if found.lines == 0 => self.notify_tr("No hairlines found on those pages"),
            Ok(found) => {
                // The page rasters, tiles and thumbnails show the old content at the same scale.
                for v in self.views.iter_mut().filter(|v| v.id == doc) {
                    v.invalidate_content();
                }
                let (n, p) = (found.lines.to_string(), found.pages.to_string());
                match (found.lines, found.pages) {
                    // One stroke can only be on one page.
                    (1, _) => self.notify_tr("Fixed 1 hairline on 1 page"),
                    (_, 1) => self.notify_fmt("Fixed {n} hairlines on 1 page", &[("n", &n)]),
                    _ => self.notify_fmt("Fixed {n} hairlines on {p} pages", &[("n", &n), ("p", &p)]),
                }
            }
            Err(EditError::Cancelled) => self.notify_tr("Fixing hairlines was cancelled"),
            Err(e) => self.notify(e.to_string()),
        }
    }
}
