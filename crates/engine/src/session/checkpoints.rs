//! Checkpoints: document states the user names, and going back to one.

use super::editing::sync_script_history;
use super::{DocId, EditError, Label, MAX_UNDO, Scope, Session, guard};
use crate::history::{Checkpoint, MAX_CHECKPOINT_NAME_CHARS, MAX_CHECKPOINTS};

impl Session {
    /// Keep the document as it is now under `name`, which is trimmed and must be new among this
    /// document's checkpoints. Nothing in the document changes. Returns the checkpoint's index.
    pub fn add_checkpoint(&mut self, id: DocId, name: &str) -> Result<usize, EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err(EditError::Invalid("a checkpoint needs a name on one line".into()));
        }
        if name.chars().count() > MAX_CHECKPOINT_NAME_CHARS {
            return Err(EditError::Invalid(format!("a checkpoint name can have at most {MAX_CHECKPOINT_NAME_CHARS} characters")));
        }
        if editor.checkpoints.iter().any(|s| s.name == name) {
            return Err(EditError::Invalid(format!("there is already a checkpoint named {name:?}")));
        }
        if editor.checkpoints.len() >= MAX_CHECKPOINTS {
            return Err(EditError::Invalid(format!("a document keeps at most {MAX_CHECKPOINTS} checkpoints; delete one first")));
        }
        editor.checkpoints.push(Checkpoint { name: name.to_owned(), cos: editor.cos.clone(), keys: editor.keys.clone() });
        Ok(editor.checkpoints.len() - 1)
    }

    /// Forget checkpoint `index`. Returns its name.
    pub fn remove_checkpoint(&mut self, id: DocId, index: usize) -> Result<String, EditError> {
        let editor = self.doc_mut(id)?.editor.as_mut().ok_or_else(no_checkpoint)?;
        if index >= editor.checkpoints.len() {
            return Err(no_checkpoint());
        }
        Ok(editor.checkpoints.remove(index).name)
    }

    /// Bring back checkpoint `index`. This is an ordinary step: [`Session::undo`] returns to the
    /// state from before it, and the checkpoint stays. Returns the step's label.
    pub fn restore_checkpoint(&mut self, id: DocId, index: usize) -> Result<Label, EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or_else(no_checkpoint)?;
        let checkpoint = editor.checkpoints.get(index).ok_or_else(no_checkpoint)?.clone();
        let label = Label::with("Restore checkpoint {name}", checkpoint.name);
        let previous = std::mem::replace(&mut editor.cos, checkpoint.cos);
        let previous_keys = std::mem::replace(&mut editor.keys, checkpoint.keys);
        let lineage = editor.redaction_lineage.clone();
        editor.undo.push((label.clone(), previous, previous_keys, Scope::Full, lineage));
        Self::adopt_keys(doc);
        let refreshed = guard(|| Self::refresh_restored(doc, Scope::Full)).unwrap_or_else(|m| Err(EditError::Reopen(m)));
        if let Err(e) = refreshed {
            if let Some(ed) = doc.editor.as_mut()
                && let Some((_, previous, keys, _, lineage)) = ed.undo.pop()
            {
                ed.cos = previous;
                ed.keys = keys;
                ed.redaction_lineage = lineage;
            }
            Self::adopt_keys(doc);
            if !matches!(guard(|| Self::refresh(doc)), Ok(Ok(()))) {
                Self::show_released(doc);
            }
            return Err(e);
        }
        if let Some(editor) = doc.editor.as_mut() {
            editor.redo.clear();
            if editor.undo.len() > MAX_UNDO {
                editor.undo.remove(0);
            }
        }
        doc.edit_notices.clear();
        Self::sync_dirty(doc);
        if let Some(editor) = doc.editor.as_ref()
            && let Some((_, previous, _, _, _)) = editor.undo.last()
        {
            sync_script_history(doc, previous, &editor.cos);
        }
        doc.xfa_exited.clear();
        doc.generation += 1;
        Ok(label)
    }
}

fn no_checkpoint() -> EditError {
    EditError::Invalid("there is no such checkpoint".into())
}
