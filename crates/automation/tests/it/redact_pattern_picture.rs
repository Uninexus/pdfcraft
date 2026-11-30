//! `redact_apply` over a scan painted through a tiling pattern: the painting is one path, removed
//! whole, so the picture goes outside the marks too, and the reply must say so.

use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};

/// Two pages, each painting a black picture over [0 0 300 300] of a 300 x 400 page: page 1 through
/// a tiling pattern, page 2 as an ordinary image.
fn pdf() -> Vec<u8> {
    let page = |resources: &str, contents: u32| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Resources << {resources} >> /Contents {contents} 0 R >>")
    };
    let stream = |dict: &str, data: &str| format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len());
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page("/Pattern << /P0 7 0 R >>", 5),
        page("/XObject << /Im 8 0 R >>", 6),
        stream("", "/Pattern cs /P0 scn 0 0 300 300 re f"),
        stream("", "q 300 0 0 300 0 0 cm /Im Do Q"),
        stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 300 300] /XStep 300 /YStep 300 \
             /Resources << /XObject << /Im 8 0 R >> >>",
            "q 300 0 0 300 0 0 cm /Im Do Q",
        ),
        stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode", "00000000>"),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

/// Whether the pixel at (x, y) points from the top left of `page` is dark.
fn dark(a: &mut Automation, doc: &Value, page: usize, x: u32, y: u32) -> bool {
    let (width, _, rgba) = a.render_pixels(doc.as_u64().unwrap(), page, 1.0).unwrap();
    let at = (y * width + x) as usize * 4;
    rgba[at] < 128
}

#[test]
fn applying_over_a_pattern_painted_picture_says_the_whole_picture_went() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("in.pdf"), pdf()).unwrap();
    let mut a = Automation::new().with_root(dir.path()).unwrap();
    let doc = ok(&mut a, "doc_open", json!({ "path": "in.pdf" }))["doc"].clone();
    // Far from both marks: the bottom right of each picture.
    assert!(dark(&mut a, &doc, 1, 250, 350) && dark(&mut a, &doc, 2, 250, 350));

    ok(&mut a, "redact_mark", json!({ "doc": doc, "page": 1, "rect": [20, 150, 60, 180] }));
    let patterned = ok(&mut a, "redact_apply", json!({ "doc": doc }));
    assert!(!dark(&mut a, &doc, 1, 250, 350), "the whole picture is gone");
    assert_eq!(patterned["whole_pictures_removed"]["pages"], json!([1]), "{patterned}");
    assert_eq!(patterned["whole_pictures_removed"]["count"], 1, "{patterned}");
    assert!(patterned["warnings"].to_string().contains("whole"), "{patterned}");

    // An ordinary image under a mark loses only the marked pixels, and nothing is said.
    ok(&mut a, "redact_mark", json!({ "doc": doc, "page": 2, "rect": [20, 150, 60, 180] }));
    let ordinary = ok(&mut a, "redact_apply", json!({ "doc": doc }));
    assert!(dark(&mut a, &doc, 2, 250, 350), "the rest of the image stays");
    assert_eq!(ordinary["whole_pictures_removed"]["pages"], json!([]), "{ordinary}");
    assert!(ordinary.get("warnings").is_none(), "{ordinary}");
}
