//! Human review decisions on accessibility rules, kept in a JSON file of their own (never inside
//! the PDF) and tied to the exact bytes of the revision reviewed. The `accessibility_review_*`
//! tools and the Accessibility Checker panel read and write the same file.

use std::collections::BTreeSet;

use pdfcraft_a11y::{ReviewDecision, ReviewOutcome, Rule};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A review file is a few KiB of JSON; anything larger is not one.
pub const MAX_SIDECAR_BYTES: u64 = 1 << 20;
/// The longest note, in UTF-8 bytes, a decision carries.
pub const MAX_NOTE_BYTES: usize = 4096;

const INVALID: &str = "unsupported or invalid accessibility review sidecar";
const NOT_ONE: &str = "file is not an accessibility review sidecar";

/// What a review file is tied to: the SHA-256 of the document's bytes, in hex.
pub fn revision_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The decisions in a JSON array, for a document of `pages` pages.
pub fn parse_decisions(value: &Value, pages: usize) -> Result<Vec<ReviewDecision>, String> {
    let rows = value.as_array().ok_or("decisions must be an array")?;
    let mut seen = BTreeSet::new();
    rows.iter()
        .map(|row| {
            let fields = row.as_object().ok_or("each decision must be an object")?;
            if fields.keys().any(|key| !matches!(key.as_str(), "rule" | "decision" | "page" | "note")) {
                return Err("unknown decision property".to_owned());
            }
            let rule = row["rule"].as_str().and_then(Rule::from_id).ok_or("decision has an unknown rule")?;
            let outcome = row["decision"].as_str().ok_or("decision status is required")?;
            let outcome = ReviewOutcome::from_id(outcome).ok_or("decision must be accepted, needs_work or skipped")?;
            let page = match row.get("page").filter(|value| !value.is_null()) {
                Some(value) => {
                    let page = value.as_u64().ok_or("decision page must be positive")?;
                    if page == 0 || page > pages as u64 {
                        return Err("decision page is outside the document".to_owned());
                    }
                    Some(page)
                }
                None => None,
            };
            let note = match row.get("note").filter(|value| !value.is_null()) {
                Some(value) => {
                    let note = value.as_str().ok_or("decision note must be text")?;
                    if note.len() > MAX_NOTE_BYTES {
                        return Err("decision note exceeds 4096 bytes".to_owned());
                    }
                    Some(note.to_owned())
                }
                None => None,
            };
            if !seen.insert((rule.id(), page)) {
                return Err("duplicate decision for a rule and page".to_owned());
            }
            Ok(ReviewDecision { rule, outcome, page, note })
        })
        .collect()
}

/// A review file's contents.
#[derive(Clone, Debug)]
pub struct Sidecar {
    /// The file as read.
    pub value: Value,
    /// The [`revision_hash`] of the document it reviews.
    pub sha256: String,
    pub decisions: Vec<ReviewDecision>,
}

/// Read a review file's bytes. The error says what is wrong with them.
pub fn parse_sidecar(bytes: &[u8]) -> Result<Sidecar, String> {
    if bytes.len() as u64 > MAX_SIDECAR_BYTES {
        return Err(NOT_ONE.into());
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| NOT_ONE)?;
    let sha256 = value["sha256"].as_str().ok_or("review sidecar has no document hash")?.to_owned();
    let pages = value["pages"].as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| *n > 0).ok_or(INVALID)?;
    if value["schema"] != 1 || sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(INVALID.into());
    }
    let decisions = parse_decisions(&value["decisions"], pages)?;
    Ok(Sidecar { value, sha256, decisions })
}

/// A review file for the revision with hash `sha256`, dated `date`.
pub fn sidecar(date: &str, sha256: &str, pages: usize, decisions: &[ReviewDecision]) -> Value {
    let rows: Vec<Value> =
        decisions.iter().map(|d| json!({ "rule": d.rule.id(), "decision": d.outcome.id(), "page": d.page, "note": d.note })).collect();
    json!({ "schema": 1, "date": date, "sha256": sha256, "pages": pages, "decisions": rows })
}
