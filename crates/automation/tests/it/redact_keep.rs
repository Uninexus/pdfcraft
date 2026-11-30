//! `redact_mark` with `keep_first` and `keep_last`: partial redaction of a pattern match, end to
//! end through mark, apply, save and reopen.

use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};

fn call(a: &mut Automation, tool: &str, args: Value) -> Result<Value, String> {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => Ok(v),
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => Err(e.to_string()),
    }
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    call(a, tool, args.clone()).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
}

fn page_text(a: &mut Automation, doc: u64) -> String {
    ok(a, "text_extract", json!({ "doc": doc }))["pages"][0]["text"].as_str().unwrap().to_string()
}

fn start(name: &str, text: &str) -> (Automation, u64, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("pdfcraft-redact-keep-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.txt"), text).unwrap();
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_700_000_000);
    let doc = ok(&mut a, "doc_create", json!({ "from": "text", "path": "t.txt" }))["doc"].as_u64().unwrap();
    (a, doc, dir)
}

#[test]
/// Keeping the last four digits of a card number removes the other twelve from the saved page and
/// leaves the four; a SIN keeps its first three; a match no longer than the kept ends is not marked.
fn keep_last_and_keep_first_leave_the_ends_of_a_match_readable() {
    let (mut a, doc, dir) = start("ends", "Card 4539 1488 0343 6467 on file\nSIN 130-692-544 here");
    let card = ok(&mut a, "redact_mark", json!({ "doc": doc, "pattern": "credit-card", "keep_last": 4 }));
    assert_eq!((card["marked"].clone(), card["left_readable"].clone()), (json!(1), json!(0)));
    let sin = ok(&mut a, "redact_mark", json!({ "doc": doc, "pattern": "sin", "keep_first": 3 }));
    assert_eq!(sin["marked"], 1);
    assert!(page_text(&mut a, doc).contains("4539 1488"), "marks alone remove nothing");
    ok(&mut a, "redact_apply", json!({ "doc": doc }));
    ok(&mut a, "doc_save", json!({ "doc": doc, "path": "out.pdf" }));
    let reopened = ok(&mut a, "doc_open", json!({ "path": "out.pdf" }))["doc"].as_u64().unwrap();
    let text = page_text(&mut a, reopened);
    for gone in ["4539", "1488", "0343", "692", "544"] {
        assert!(!text.contains(gone), "{gone} must be removed: {text}");
    }
    for kept in ["6467", "130", "Card", "on file", "SIN", "here"] {
        assert!(text.contains(kept), "{kept} must remain: {text}");
    }

    // Ends that cover the whole match leave nothing to mark: the call says so and changes nothing.
    let (mut b, doc, dir2) = start("short", "Ship to K1A 0B1 today");
    let err = call(&mut b, "redact_mark", json!({ "doc": doc, "pattern": "ca-postal-code", "keep_first": 3, "keep_last": 3 })).unwrap_err();
    assert!(err.contains("leave every one of them readable"), "{err}");
    let none = call(&mut b, "redact_clear", json!({ "doc": doc })).unwrap_err();
    assert!(none.contains("no redaction marks"), "no mark was made: {none}");
    // One of two matches is long enough: it is marked, the short one counted as left readable.
    let (mut c, doc, dir3) = start("mixed", "Codes 12-34 and 4539 1488 0343 6467 end");
    let r = ok(&mut c, "redact_mark", json!({ "doc": doc, "regex": "[0-9][0-9 -]*[0-9]", "keep_last": 4 }));
    assert_eq!((r["marked"].clone(), r["left_readable"].clone()), (json!(1), json!(1)), "{r}");
    assert!(r["warning"].as_str().unwrap().contains("stay readable"), "{r}");
    for d in [dir, dir2, dir3] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
/// Hostile or misplaced arguments are refused with a message and mark nothing.
fn keep_arguments_are_checked() {
    let (mut a, doc, dir) = start("args", "Card 4539 1488 0343 6467");
    for (args, needle) in [
        (json!({ "pattern": "credit-card", "keep_last": -1 }), "from 0 to 64"),
        (json!({ "pattern": "credit-card", "keep_first": 65 }), "from 0 to 64"),
        (json!({ "pattern": "credit-card", "keep_last": 9_007_199_254_740_993_i64 }), "from 0 to 64"),
        (json!({ "pattern": "credit-card", "keep_last": 2.5 }), "integer"),
        (json!({ "find": "Card", "keep_last": 1 }), "only to pattern or regex"),
        (json!({ "whole_pages": true, "keep_first": 1 }), "only to pattern or regex"),
    ] {
        let mut full = args.clone();
        full["doc"] = json!(doc);
        let err = call(&mut a, "redact_mark", full).unwrap_err();
        assert!(err.contains(needle), "{args}: {err}");
    }
    // A value of 0 is the old behaviour, even beside find.
    assert_eq!(ok(&mut a, "redact_mark", json!({ "doc": doc, "find": "Card", "keep_last": 0 }))["marked"], 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Keeping the ends covers only the middle (one character here), but applying still looks for
/// the whole value: the title that holds it goes and the bookmark is counted. The marks are
/// applied after a save and reopen, and after being copied and pasted as XFDF.
#[test]
fn applying_looks_for_the_whole_value_whose_ends_are_kept() {
    let (mut a, doc, _dir) = start("whole", "id 123456789 end");
    ok(&mut a, "doc_set_info", json!({ "doc": doc, "key": "Title", "value": "File of 123456789" }));
    ok(&mut a, "doc_set_info", json!({ "doc": doc, "key": "Subject", "value": "Client file" }));
    ok(&mut a, "bookmark_add", json!({ "doc": doc, "title": "Case 123456789", "page": 1 }));
    ok(&mut a, "redact_mark", json!({ "doc": doc, "regex": "\\d{9}", "keep_first": 4, "keep_last": 4 }));
    ok(&mut a, "doc_save", json!({ "doc": doc, "path": "marked.pdf" }));
    for pasted in [false, true] {
        let doc = ok(&mut a, "doc_open", json!({ "path": "marked.pdf" }))["doc"].as_u64().unwrap();
        if pasted {
            let xfdf = ok(&mut a, "comments_copy", json!({ "doc": doc, "comments": [[1, 1]] }))["xfdf"].clone();
            ok(&mut a, "redact_clear", json!({ "doc": doc }));
            ok(&mut a, "comments_paste", json!({ "doc": doc, "page": 1, "xfdf": xfdf }));
        }
        let applied = ok(&mut a, "redact_apply", json!({ "doc": doc }));
        assert_eq!(applied["still_holding"]["bookmarks"], 1, "pasted {pasted}: {applied}");
        let info = ok(&mut a, "doc_info", json!({ "doc": doc })).to_string();
        assert!(!info.contains("File of"), "pasted {pasted}: {info}");
        assert!(info.contains("Client file"), "pasted {pasted}: {info}");
        let text = page_text(&mut a, doc);
        assert!(text.contains("1234") && text.contains("6789") && !text.contains("123456789"), "{text}");
        // The doc_open above would otherwise find the changed document still open.
        ok(&mut a, "doc_close", json!({ "doc": doc, "discard_changes": true }));
    }
}

/// A one-page PDF drawing `content`, with Helvetica as `/F1`.
fn page_pdf(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// A scan with an invisible text layer. The black picture stands for the scanned "123-45", which
/// reaches x = 160; the layer's glyphs only estimate those places and put the end of "45" short
/// of it. Cutting the box by the layer would leave part of the scanned digits readable, so the
/// match is covered whole.
#[test]
fn a_match_over_a_scan_is_not_cut_by_its_invisible_text_layer() {
    const SCAN_END: f64 = 160.0;
    let (mut a, _, dir) = start("scan", "unused");
    let scan = "q 55 0 0 20 105 695 cm BI /W 1 /H 1 /BPC 8 /CS /G /F /AHx ID 00> EI Q BT 3 Tr /F1 14 Tf 72 700 Td (SSN 123-45-6789) Tj ET";
    std::fs::write(dir.join("scan.pdf"), page_pdf(scan)).unwrap();
    let doc = ok(&mut a, "doc_open", json!({ "path": "scan.pdf" }))["doc"].as_u64().unwrap();
    let marked = ok(&mut a, "redact_mark", json!({ "doc": doc, "pattern": "ssn", "keep_last": 4 }));
    let right = ok(&mut a, "comment_list", json!({ "doc": doc }))["comments"][0]["rect"][2].as_f64().unwrap();
    assert!(right >= SCAN_END, "the scanned digits reach {SCAN_END} but the box ends at {right}");
    assert_eq!((marked["marked"].clone(), marked["marked_whole"].clone()), (json!(1), json!(1)), "{marked}");
    assert!(marked["warning"].as_str().unwrap().contains("marked whole"), "{marked}");
    ok(&mut a, "redact_apply", json!({ "doc": doc }));
    let text = page_text(&mut a, doc);
    assert!(text.contains("SSN") && !text.contains("6789"), "{text}");

    // A match with no more characters than are kept is still covered on a scan, not left readable;
    // a picture elsewhere on the page changes nothing.
    std::fs::write(dir.join("short.pdf"), page_pdf(scan)).unwrap();
    let doc = ok(&mut a, "doc_open", json!({ "path": "short.pdf" }))["doc"].as_u64().unwrap();
    let marked = ok(&mut a, "redact_mark", json!({ "doc": doc, "pattern": "ssn", "keep_last": 64 }));
    assert_eq!((marked["marked_whole"].clone(), marked["left_readable"].clone()), (json!(1), json!(0)), "{marked}");
    let apart = "q 40 0 0 40 500 40 cm BI /W 1 /H 1 /BPC 8 /CS /G /F /AHx ID 00> EI Q BT /F1 14 Tf 72 700 Td (SSN 123-45-6789) Tj ET";
    std::fs::write(dir.join("apart.pdf"), page_pdf(apart)).unwrap();
    let doc = ok(&mut a, "doc_open", json!({ "path": "apart.pdf" }))["doc"].as_u64().unwrap();
    let marked = ok(&mut a, "redact_mark", json!({ "doc": doc, "pattern": "ssn", "keep_last": 4 }));
    assert_eq!((marked["marked_whole"].clone(), marked.get("warning")), (json!(0), None), "{marked}");
    ok(&mut a, "redact_apply", json!({ "doc": doc }));
    assert!(page_text(&mut a, doc).contains("6789"));
    std::fs::remove_dir_all(dir).unwrap();
}
