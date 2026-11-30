//! `redact_folder`: search and redact every PDF in a folder into copies, as Redact files in a
//! folder runs it (the engine's `redact_folder`).

use pdfcraft_engine::redact_folder::{self, Options, Outcome, Target};
use pdfcraft_engine::{REDACT_MAX_WORDS, REDACTION_CODE_SETS, RedactPattern, RedactRegex, RedactValidator, RedactionCodeSet, redact_word_list};

use super::error::{Result, ToolError, failed};
use super::json::Args;
use super::redact::{allowed_codes, keep_args, shown};
use super::{Automation, Path, Value, json};

/// The text over each redaction: `overlay` as written, or `codes` of a built-in `code_set`,
/// checked as `redact_mark` checks them; empty for none.
fn overlay_arg(a: &Args) -> Result<String> {
    let has_codes = a.get("codes").is_some();
    match (a.opt_str("overlay")?, a.opt_str("code_set")?) {
        (Some(_), Some(_)) => Err(ToolError::InvalidArgs("pass overlay or code_set with codes, not both".into())),
        (Some(_), None) if has_codes => {
            Err(ToolError::InvalidArgs("codes needs code_set; overlay is literal text, so drop codes or use a code set".into()))
        }
        (Some(o), None) => Ok(o.trim().to_string()),
        (None, Some(id)) => {
            let picked = a.strs("codes")?;
            let set = RedactionCodeSet::from_id(id).ok_or_else(|| {
                let ids: Vec<_> = REDACTION_CODE_SETS.iter().map(|s| s.id).collect();
                ToolError::InvalidArgs(format!("unknown code_set {id:?}; allowed: {}", ids.join(", ")))
            })?;
            let allowed = || format!("allowed in {}: {}", set.id, allowed_codes(set.codes));
            match set.overlay(&picked) {
                Ok(o) if !o.is_empty() => Ok(o),
                Ok(_) => Err(ToolError::InvalidArgs(format!("codes is empty; {}", allowed()))),
                Err(bad) => Err(ToolError::InvalidArgs(format!("unknown code {}; {}", shown(bad), allowed()))),
            }
        }
        (None, None) if has_codes => Err(ToolError::InvalidArgs("codes needs code_set".into())),
        (None, None) => Ok(String::new()),
    }
}

impl Automation {
    pub(crate) fn redact_folder(&self, a: &Args) -> Result<Value> {
        let case_sensitive = a.opt_bool("case_sensitive")?.unwrap_or(false);
        let whole_words = a.opt_bool("whole_words")?.unwrap_or(false);
        let expression = a.opt_str("regex")?;
        if a.get("validate").is_some() && expression.is_none() {
            return Err(ToolError::InvalidArgs("validate applies only to regex".into()));
        }
        let target = match (a.get("words"), a.opt_str("pattern")?) {
            _ if expression.is_some() && (a.get("words").is_some() || a.get("pattern").is_some()) => {
                return Err(ToolError::InvalidArgs("pass exactly one of words, pattern or regex".into()));
            }
            (None, None) if expression.is_some() => {
                if case_sensitive || whole_words {
                    return Err(ToolError::InvalidArgs("case_sensitive and whole_words apply only to words".into()));
                }
                let validator = match a.opt_str("validate")? {
                    Some(v) => Some(RedactValidator::from_id(v).ok_or_else(|| ToolError::InvalidArgs(format!("unknown validate {v:?}")))?),
                    None => None,
                };
                let source = expression.unwrap_or_default();
                Target::Regex(RedactRegex::new(source, validator).map_err(|e| ToolError::InvalidArgs(e.to_string()))?)
            }
            (Some(_), None) => {
                let raw = a.strs("words")?;
                if raw.len() > REDACT_MAX_WORDS {
                    return Err(ToolError::InvalidArgs(format!("words has {} entries; at most {REDACT_MAX_WORDS} are allowed", raw.len())));
                }
                let words = redact_word_list(&raw.join("\n"));
                if words.is_empty() {
                    return Err(Args::wrong("words", "at least one non-empty word or phrase"));
                }
                Target::Words { words, case_sensitive, whole_words }
            }
            (None, Some(id)) => {
                if case_sensitive || whole_words {
                    return Err(ToolError::InvalidArgs("case_sensitive and whole_words apply only to words".into()));
                }
                Target::Pattern(RedactPattern::from_id(id).ok_or_else(|| ToolError::InvalidArgs(format!("unknown pattern {id:?}")))?)
            }
            _ => return Err(ToolError::InvalidArgs("pass exactly one of words, pattern or regex".into())),
        };
        let (keep_first, keep_last) = keep_args(a)?;
        let keeps = keep_first > 0 || keep_last > 0;
        let overlay = overlay_arg(a)?;
        let requested = a.str("folder")?;
        let out = a.str("out")?;
        if requested.is_empty() || out.is_empty() {
            return Err(ToolError::InvalidArgs("folder and out must be folder paths".into()));
        }
        let folder = self.resolve(requested, false)?;
        if !folder.is_dir() {
            return Err(failed(format!("{requested} is not a folder: pass the folder that holds the PDFs")));
        }
        let options = Options {
            target,
            recursive: a.opt_bool("recursive")?.unwrap_or(false),
            output: self.resolve(out, true)?,
            remove_hidden: a.opt_bool("remove_hidden")?.unwrap_or(false),
            recognize_scans: a.opt_bool("recognize_scans")?.unwrap_or(true),
            overlay,
            keep_first,
            keep_last,
        };
        let name = |path: &Path| path.strip_prefix(&folder).unwrap_or(path).to_string_lossy().replace('\\', "/");
        let numbered = |pages: &[usize]| pages.iter().map(|p| p.saturating_add(1)).collect::<Vec<_>>();
        let mut files = Vec::new();
        // Matches left readable and matches covered whole, over all files.
        let (mut left, mut covered) = (0usize, 0usize);
        // Copies where a picture went whole.
        let mut lost = 0usize;
        let summary = redact_folder::redact_folder(&folder, &options, &|| false, &mut |_, file| {
            let mut entry = match &file.outcome {
                Outcome::Redacted { output, matches, still_holding, unsearched, recognized, left_readable, whole, whole_pictures } => {
                    let mut entry = json!({ "outcome": "redacted",
                        "output": output.to_string_lossy(), "matches": matches, "still_holding": still_holding,
                        "unsearched_pages": numbered(unsearched), "recognized_pages": numbered(recognized) });
                    // As redact_apply says it; `count` is of pages.
                    entry["whole_pictures_removed"] = json!({ "count": whole_pictures.len(), "pages": numbered(whole_pictures) });
                    lost = lost.saturating_add(usize::from(!whole_pictures.is_empty()));
                    if keeps {
                        entry["left_readable"] = json!(left_readable);
                        entry["redacted_whole"] = json!(whole);
                        left = left.saturating_add(*left_readable);
                        covered = covered.saturating_add(*whole);
                    }
                    entry
                }
                Outcome::AllReadable { matches, unsearched, recognized } => {
                    left = left.saturating_add(*matches);
                    json!({ "outcome": "left_readable", "left_readable": matches,
                        "unsearched_pages": numbered(unsearched), "recognized_pages": numbered(recognized) })
                }
                Outcome::NoMatch { unsearched, recognized } => {
                    json!({ "outcome": "no_match", "unsearched_pages": numbered(unsearched), "recognized_pages": numbered(recognized) })
                }
                Outcome::Skipped(reason) => json!({ "outcome": "skipped", "reason": reason }),
            };
            entry["file"] = json!(name(&file.path));
            files.push(entry);
        })
        .map_err(failed)?;
        let mut result = json!({
            "files_found": summary.files_found,
            "redacted": summary.redacted,
            "no_match": summary.no_match,
            "skipped": summary.skipped,
            "capped": summary.capped,
            "files": files,
        });
        let mut warnings = Vec::new();
        if let Some(why) = &summary.unrecognized {
            warnings.push(format!("scanned pages were not recognized, so they were not searched: {why}"));
        }
        if keeps {
            result["all_left_readable"] = json!(summary.all_readable);
        }
        if lost > 0 {
            warnings.push(format!(
                "{lost} copy/copies lost a picture whole because it couldn't be erased in part, which may include parts outside the marks; whole_pictures_removed names the pages, and the originals are unchanged"
            ));
        }
        if left > 0 {
            warnings.push(format!(
                "{left} match(es) have no more letters or digits than keep_first and keep_last leave readable, so they were NOT redacted and stay readable ({} file(s) got no copy for this reason)",
                summary.all_readable
            ));
        }
        if covered > 0 {
            warnings.push(format!(
                "{covered} match(es) on or over a picture, or found by text recognition only, were redacted whole, keeping nothing readable: where their characters are is not known reliably"
            ));
        }
        if !warnings.is_empty() {
            result["warnings"] = json!(warnings);
        }
        Ok(result)
    }
}
