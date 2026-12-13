//! Convert colours run off the session's thread: heavy artwork and large pictures can take many
//! seconds, so the run reports how far it is and can be stopped. The result is one undo step, or
//! nothing.

use crate::session::BegunEdit;
use crate::{ColoursConverted, DocId, Edit, EditError, Session, guard};

/// The edit as prepared on the session's thread, independent of the session.
pub struct ConvertColoursJob {
    begun: BegunEdit,
}

/// The rewritten document, ready for [`Session::apply_convert_colours`], and what was changed.
pub struct ConvertColoursDone {
    begun: BegunEdit,
    pub converted: ColoursConverted,
}

/// The picture decoder Convert colours recolours images with.
pub(crate) fn recolour_for(doc: &pdfcraft_cos::Document, s: &pdfcraft_cos::Stream, t: pdfcraft_edit::ColourTarget) -> Option<pdfcraft_cos::Stream> {
    let target = match t {
        pdfcraft_edit::ColourTarget::Gray => pdfcraft_optimize::ImageTarget::Gray,
        pdfcraft_edit::ColourTarget::Rgb => pdfcraft_optimize::ImageTarget::Rgb,
        pdfcraft_edit::ColourTarget::Cmyk => pdfcraft_optimize::ImageTarget::Cmyk,
    };
    pdfcraft_optimize::recolour_image(doc, s, target)
}

impl Session {
    /// Capture what [`Edit::ConvertColours`] on `pages` (0-based) of document `id` needs. Errors
    /// when the document can't be changed. `None`: there is nothing to do.
    pub fn convert_colours_job(
        &mut self,
        id: DocId,
        pages: Vec<usize>,
        settings: pdfcraft_edit::ConvertColours,
    ) -> Result<Option<ConvertColoursJob>, EditError> {
        Ok(self.begin_edit(id, Edit::ConvertColours { pages, settings })?.map(|begun| ConvertColoursJob { begun }))
    }

    /// Keep what [`ConvertColoursJob::run`] did as one undo step, "Convert colours" (none when no
    /// colour or picture was changed), and return the counts. Refused when the document changed since the
    /// job was taken.
    pub fn apply_convert_colours(&mut self, id: DocId, done: ConvertColoursDone) -> Result<ColoursConverted, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if !done.begun.made_from(doc) {
            return Err(EditError::Invalid("the document changed while its colours were being converted; nothing was changed, try again".into()));
        }
        if done.converted.colours > 0 || done.converted.images > 0 {
            self.finish_edit(id, done.begun, Ok(()))?;
        }
        Ok(done.converted)
    }
}

impl ConvertColoursJob {
    /// Rewrite the pages. `progress(done, total)`, in pages, is asked before each page and every
    /// so often inside one; `false` stops with [`EditError::Cancelled`]. A panic is returned as
    /// an error, so a worker thread always reports back.
    pub fn run(mut self, progress: impl Fn(usize, usize) -> bool) -> Result<ConvertColoursDone, EditError> {
        let Edit::ConvertColours { pages, settings } = &self.begun.edit else {
            return Err(EditError::Invalid("not a colour conversion".into()));
        };
        let next = &mut self.begun.next;
        let converted = guard(|| pdfcraft_edit::convert_colours_watched(next, pages, settings, &mut recolour_for, &progress))
            .map_err(|m| EditError::Invalid(format!("Convert colours failed unexpectedly ({m}); the document was not changed")))??
            .ok_or(EditError::Cancelled)?;
        Ok(ConvertColoursDone { begun: self.begun, converted })
    }
}
