//! Print production ▸ Convert colours (Acrobat's Convert Colors): the target
//! space, what to convert, the pages. Convert counts first and says what changed.

use std::sync::Arc;

use pdfcraft_engine::convert_colours_job::ConvertColoursDone;
use pdfcraft_engine::{ColourTarget, ConvertColours, DocId, EditError};

use craft::pages::PageRange;
use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::ui::contract::Bind;
use craft::ui::dialog::dialog_id;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;

use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};
use crate::workflows::job_count::JobCount;

/// The dialog's key.
const KEY: &str = "prepress.convert_colors";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ConvertColoursDraft {
    pub settings: ConvertColours,
    pub range: PageRange,
    /// The document `range` was chosen for.
    pub doc: Option<DocId>,
}

/// A running conversion: the count the job and the progress card share.
pub struct ConvertColoursRun {
    progress: Arc<JobCount>,
}

impl ConvertColoursDraft {
    /// A range chosen for another document (pages 4–5 of a long one) means nothing on this one.
    pub fn for_document(&mut self, id: DocId) {
        if self.doc != Some(id) {
            self.range = PageRange::default();
            self.doc = Some(id);
        }
    }

    /// The target's id in the dialog's choice row.
    fn target_id(target: ColourTarget) -> &'static str {
        match target {
            ColourTarget::Gray => "gray",
            ColourTarget::Rgb => "rgb",
            ColourTarget::Cmyk => "cmyk",
        }
    }

    /// Puts the values into the dialog's rows.
    fn write(&self, f: &mut DialogFields) {
        let s = &self.settings;
        f.set("target", Self::target_id(s.target));
        f.set("preserve_black", s.preserve_black);
        f.set("images", s.images);
        f.set("annotations", s.annotations);
        f.set("range", PageRangeOptions::field_value(&self.range));
    }

    /// Takes the dialog's values.
    fn read(&mut self, f: &DialogFields) {
        let s = &mut self.settings;
        s.target = [ColourTarget::Gray, ColourTarget::Rgb, ColourTarget::Cmyk]
            .into_iter()
            .find(|t| Some(Self::target_id(*t)) == f.text("target"))
            .unwrap_or(s.target);
        s.preserve_black = f.bool("preserve_black").unwrap_or(s.preserve_black);
        s.images = f.bool("images").unwrap_or(s.images);
        s.annotations = f.bool("annotations").unwrap_or(s.annotations);
        if let Some(range) = PageRangeOptions::value(f, "range") {
            self.range = range;
        }
    }
}

/// The rows of the dialog for a document of `count` pages with `current` on screen.
fn params(count: usize, current: usize) -> Vec<Param> {
    let target = vec![
        (ConvertColoursDraft::target_id(ColourTarget::Gray).to_string(), tl!("Grayscale").into()),
        (ConvertColoursDraft::target_id(ColourTarget::Rgb).to_string(), tl!("RGB").into()),
        (ConvertColoursDraft::target_id(ColourTarget::Cmyk).to_string(), tl!("CMYK").into()),
    ];
    vec![
        Param::new("target", tl!("Convert to"), ParamKind::radio(target, Some("gray".to_string()))),
        Param::read_only_text("target_note", "", tl!("By the standard device formulas; profiles are not applied.")).full_width(),
        Param::new("preserve_black", tl!("Preserve black"), ParamKind::bool(true)),
        Param::read_only_text("black_note", "", tl!("pure black stays 100% K or gray 0 instead of a mix")).full_width(),
        Param::new("images", tl!("Pictures too"), ParamKind::bool(true)),
        Param::read_only_text("images_note", "", tl!("re-encoded in the target space; JPEGs stay JPEG")).full_width(),
        Param::new("annotations", tl!("Comments and form fields"), ParamKind::bool(true)),
        Param::read_only_text("annotations_note", "", tl!("their appearances as well as the page")).full_width(),
        PageRangeOptions::param("range", tl!("Pages"), count, current, PageRangeChoices::CurrentFromTo),
    ]
}

impl PdfCraftApp {
    /// Opens Convert Colours over the active document.
    pub(crate) fn open_convert_colours(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(0, |d| d.info.pages.len());
        let current = self.views[i].current();
        self.convert_colours_draft.for_document(id);
        let mut fields = DialogFields::new();
        self.convert_colours_draft.write(&mut fields);
        let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
            let ready = PageRangeOptions::value(fields, "range").unwrap_or_default().pages(count, current, &[]);
            ParamDialog::new(KEY, tl!("Convert colours"), params(count, current))
                .values(Bind::bound(fields))
                .ok_label(Label::from(tl!("Convert")))
                .ok_enabled(!ready.is_empty())
        });
        crate::dialogs::host::open(self, dialog);
    }

    /// Converts when the dialog was answered with OK.
    pub(crate) fn convert_colours_pass(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(KEY)) else { return };
        let Some(result) = answer.ok() else { return };
        self.convert_colours_draft.read(&result.fields);
        self.convert_colours(ctx);
    }

    /// Convert, in the background: heavy artwork and large pictures can take many seconds.
    pub(crate) fn convert_colours(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        if self.convert_colours_run.is_some() {
            self.notify_tr("Colours are already being converted");
            return;
        }
        // What's typed in a form field is part of the document (#166).
        if !self.commit_form_typing(ctx) {
            return;
        }
        let count = self.session.get(id).map(|d| d.info.pages.len()).unwrap_or(0);
        let pages = self.convert_colours_draft.range.pages(count, self.views[i].current(), &[]);
        let settings = self.convert_colours_draft.settings.clone();
        let total = pages.len();
        let job = match self.session.convert_colours_job(id, pages, settings) {
            Ok(Some(job)) => job,
            Ok(None) => return,
            Err(e) => return self.notify(e.to_string()),
        };
        let progress = Arc::new(JobCount::default());
        progress.set(0, total);
        let (count, wake) = (progress.clone(), self.wake.clone());
        self.convert_colours_jobs.submit(id, Default::default(), move |_| {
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
        self.convert_colours_run = Some(ConvertColoursRun { progress });
        self.post_convert_colours_progress();
    }

    /// Stop a running conversion (nothing changes).
    pub(crate) fn cancel_convert_colours(&mut self) {
        let Some(run) = &self.convert_colours_run else { return };
        run.progress.cancel();
        self.post_convert_colours_progress();
    }

    /// Shows the run's progress card.
    fn post_convert_colours_progress(&mut self) {
        let Some(run) = &self.convert_colours_run else { return };
        let (done, total) = run.progress.read();
        let cancelling = run.progress.cancelled();
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else {
            crate::i18n::fmt(
                tl!("Converting colours… page {d} of {t}"),
                &[("d", &(done + 1).min(total.max(1)).to_string()), ("t", &total.max(1).to_string())],
            )
        };
        let fraction = if total == 0 { 1.0 } else { done.min(total) as f32 / total as f32 };
        notices::set_progress(self, ProgressKey::ConvertColours, ProgressNotice { label, fraction, cancellable: !cancelling });
    }

    /// Show progress; apply the result once the job is done.
    pub(crate) fn poll_convert_colours(&mut self) {
        let Some(run) = self.convert_colours_run.as_ref() else { return };
        let progress = run.progress.clone();
        let Some(finished) = self.convert_colours_jobs.try_recv() else {
            if progress.take_change().is_some() {
                self.post_convert_colours_progress();
            }
            return;
        };
        notices::end_progress(self, ProgressKey::ConvertColours);
        self.convert_colours_run = None;
        // Cancel pressed after the last look still counts.
        let result = if progress.cancelled() { Err(EditError::Cancelled) } else { finished.result };
        self.land_convert_colours(finished.key, result);
    }

    /// Applies a finished run to `doc` as one undoable step and says what it did.
    fn land_convert_colours(&mut self, doc: DocId, result: Result<ConvertColoursDone, EditError>) {
        match result.and_then(|done| self.session.apply_convert_colours(doc, done)) {
            Ok(found) if found.colours == 0 && found.images == 0 => self.notify_tr("Nothing on those pages needed converting"),
            Ok(found) => {
                // The page rasters, tiles and thumbnails show the old colours at the same scale.
                for v in self.views.iter_mut().filter(|v| v.id == doc) {
                    v.invalidate_content();
                }
                self.notify(converted_message(found.colours, found.images, found.pages));
            }
            Err(EditError::Cancelled) => self.notify_tr("Converting colours was cancelled"),
            Err(e) => self.notify(e.to_string()),
        }
    }
}

/// What a finished conversion says.
fn converted_message(colours: usize, pictures: usize, pages: usize) -> String {
    let (c, i, p) = (colours.to_string(), pictures.to_string(), pages.to_string());
    // With no count of one, the sentence is the one catalogs already translate whole.
    if ![colours, pictures, pages].contains(&1) {
        return crate::i18n::fmt(tl!("Converted {c} colours and {i} pictures on {p} pages"), &[("c", &c), ("i", &i), ("p", &p)]);
    }
    let lang = crate::i18n::current();
    let counted = |n: usize, one: &str, many: &str| crate::i18n::trn(lang, n as u64, one, many);
    let colours = counted(colours, "{n} colour", "{n} colours");
    let pictures = counted(pictures, "{n} picture", "{n} pictures");
    let pages = counted(pages, "{n} page", "{n} pages");
    crate::i18n::fmt(tl!("Converted {colours} and {pictures} on {pages}"), &[("colours", &colours), ("pictures", &pictures), ("pages", &pages)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::pages::PageScope;

    #[test]
    fn a_page_range_does_not_follow_the_user_to_another_document() {
        let (a, b) = (DocId(1), DocId(2));
        let mut d = ConvertColoursDraft::default();
        d.for_document(a);
        let chosen = PageRange { scope: PageScope::Range, from: 4, to: Some(5), ..PageRange::default() };
        d.range = chosen;
        d.for_document(a);
        assert_eq!(d.range, chosen, "same document keeps its range");
        d.for_document(b);
        assert_eq!(d.range, PageRange::default());
        assert_eq!(d.range.pages(1, 0, &[]), vec![0]);
    }

    #[test]
    fn a_count_of_one_takes_the_singular() {
        assert_eq!(super::converted_message(2, 0, 1), "Converted 2 colours and 0 pictures on 1 page");
        assert_eq!(super::converted_message(1, 1, 3), "Converted 1 colour and 1 picture on 3 pages");
        assert_eq!(super::converted_message(4, 2, 3), "Converted 4 colours and 2 pictures on 3 pages");
    }
}
