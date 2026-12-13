//! Fix hairlines run off the session's thread: a page of heavy artwork can take many seconds, so
//! the run reports how far it is and can be stopped. The result is one undo step, or nothing.

use crate::session::BegunEdit;
use crate::{DocId, Edit, EditError, HairlinesFixed, Session, guard};

/// The edit as prepared on the session's thread, independent of the session.
pub struct HairlinesJob {
    begun: BegunEdit,
}

/// The rewritten document, ready for [`Session::apply_fix_hairlines`], and what was changed.
pub struct HairlinesDone {
    begun: BegunEdit,
    pub fixed: HairlinesFixed,
}

impl Session {
    /// Capture what [`Edit::FixHairlines`] on `pages` (0-based) of document `id` needs. Errors
    /// when the document can't be changed. `None`: there is nothing to do.
    pub fn fix_hairlines_job(&mut self, id: DocId, pages: Vec<usize>, settings: pdfcraft_edit::Hairlines) -> Result<Option<HairlinesJob>, EditError> {
        Ok(self.begin_edit(id, Edit::FixHairlines { pages, settings })?.map(|begun| HairlinesJob { begun }))
    }

    /// Keep what [`HairlinesJob::run`] did as one undo step, "Fix hairlines" (none when no
    /// stroke was changed), and return the counts. Refused when the document changed since the
    /// job was taken.
    pub fn apply_fix_hairlines(&mut self, id: DocId, done: HairlinesDone) -> Result<HairlinesFixed, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if !done.begun.made_from(doc) {
            return Err(EditError::Invalid("the document changed while its hairlines were being fixed; nothing was changed, try again".into()));
        }
        if done.fixed.lines > 0 {
            self.finish_edit(id, done.begun, Ok(()))?;
        }
        Ok(done.fixed)
    }
}

impl HairlinesJob {
    /// Rewrite the pages. `progress(done, total)`, in pages, is asked before each page and every
    /// so often inside one; `false` stops with [`EditError::Cancelled`]. A panic is returned as
    /// an error, so a worker thread always reports back.
    pub fn run(mut self, progress: impl Fn(usize, usize) -> bool) -> Result<HairlinesDone, EditError> {
        let Edit::FixHairlines { pages, settings } = &self.begun.edit else {
            return Err(EditError::Invalid("not a hairline run".into()));
        };
        let next = &mut self.begun.next;
        let fixed = guard(|| pdfcraft_edit::fix_hairlines_watched(next, pages, settings, &progress))
            .map_err(|m| EditError::Invalid(format!("Fix hairlines failed unexpectedly ({m}); the document was not changed")))??
            .ok_or(EditError::Cancelled)?;
        Ok(HairlinesDone { begun: self.begun, fixed })
    }
}
