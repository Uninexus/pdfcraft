//! Page boxes (ISO 32000-2 §14.11.2): Acrobat's Set Page Boxes and Crop, execution plan M4.4.
//!
//! The crop, bleed, trim and art boxes default to their "parent" box (crop → media; the others
//! → crop) and are clipped to the media box. Margins are measured inward from the media box in
//! default user space (unrotated), as Acrobat's dialog does.

use pdfcraft_cos::{Document, Object};

use crate::{OrganizeError, check, resolved_rotation, walk};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageBox {
    Media,
    Crop,
    Bleed,
    Trim,
    Art,
}

impl PageBox {
    pub fn key(self) -> &'static [u8] {
        match self {
            PageBox::Media => b"MediaBox",
            PageBox::Crop => b"CropBox",
            PageBox::Bleed => b"BleedBox",
            PageBox::Trim => b"TrimBox",
            PageBox::Art => b"ArtBox",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let lower = s.trim().to_ascii_lowercase();
        match lower.strip_suffix("box").unwrap_or(&lower) {
            "media" => Some(Self::Media),
            "crop" => Some(Self::Crop),
            "bleed" => Some(Self::Bleed),
            "trim" => Some(Self::Trim),
            "art" => Some(Self::Art),
            _ => None,
        }
    }
}

/// What to set a box to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxSpec {
    /// Back to its default (the parent box).
    Remove,
    /// An absolute rectangle in default user space.
    Rect([f64; 4]),
    /// Margins inward from the media box: left, bottom, right, top (default user-space units of the
    /// unrotated page; points only on a page without `/UserUnit`).
    Margins([f64; 4]),
}

/// Parses a PDF rectangle `[x0, y0, x1, y1]` into `[xmin, ymin, xmax, ymax]` as the viewer reads
/// one: the first four entries, each resolved, must all be numbers, and entries after the fourth
/// are not read. They must also be finite and give a positive width and height. Guard: one array,
/// direct or indirect, can be the box of every page, so reading it whole would cost its length
/// once per page and box (a 1,000,000-entry array shared by 100,000 pages).
fn rect_of(o: Option<&Object>, doc: &Document) -> Option<[f64; 4]> {
    let o = doc.resolve(o?);
    let v: Vec<f64> = o.as_array()?.iter().take(4).map(|x| doc.resolve(x).as_f64()).collect::<Option<_>>()?;
    if v.len() != 4 || !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    let r = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    (w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()).then_some(r)
}

/// Returns the coordinate-wise intersection of two normalized `[xmin, ymin, xmax, ymax]` rectangles.
fn intersect(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Clips rectangle `a` to `b`, returning `None` when their intersection has no positive area.
fn clip(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let r = intersect(a, b);
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

/// The effective boxes of every page: media, crop, bleed, trim, art. Each is normalized and
/// clipped as the renderer reads it ([`pdfcraft_model::Page::crop`]), so the crop box is the
/// region a viewer shows, whatever corners, extra entries or overflowing numbers the file has.
pub fn page_boxes(doc: &Document) -> Result<Vec<[[f64; 4]; 5]>, OrganizeError> {
    const OWN: [&[u8]; 3] = [b"BleedBox", b"TrimBox", b"ArtBox"];
    Ok(walk(doc)?
        .into_iter()
        .map(|(obj, mut dict)| {
            // `walk` gives the inherited attributes (media and crop box among them); the other
            // three boxes are the page's own.
            if let Some(own) = doc.get(obj).as_dict() {
                for k in OWN {
                    if let Some(v) = own.get(k) {
                        dict.set(k.to_vec(), v.clone());
                    }
                }
            }
            let page = pdfcraft_model::Page { obj, dict };
            let [bleed, trim, art] = OWN.map(|k| page.boundary_box(doc, k));
            [page.media(doc), page.crop(doc), bleed, trim, art]
        })
        .collect())
}

/// One page's boxes: the effective rectangles (as [`page_boxes`]: corners ordered, clipped to the
/// media box), which of them the file sets, which it sets but the reader ignores, and the page's
/// `/Rotate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageBoxReport {
    /// Media, crop, bleed, trim, art.
    pub boxes: [[f64; 4]; 5],
    /// Whether each of `boxes` comes from a valid entry (the media and crop boxes may be
    /// inherited from a `/Pages` node), not defaulted from its parent box.
    pub explicit: [bool; 5],
    /// Whether the key is present but its value was rejected (its first four entries are
    /// not all numbers, or give no positive width and height, or, for the other boxes, no overlap
    /// with the media box), so the box defaulted instead.
    pub ignored: [bool; 5],
    /// The page's rotation in degrees, as [`page_rotation`] gives it.
    pub rotate: i64,
}

/// Every page's boxes with which are set or ignored and the rotation, for a headless read of Set
/// Page Boxes.
pub fn page_box_report(doc: &Document) -> Result<Vec<PageBoxReport>, OrganizeError> {
    // The rectangles are the viewer's own reading ([`page_boxes`]); the flags say what the file holds.
    let effective = page_boxes(doc)?;
    Ok(walk(doc)?
        .iter()
        .zip(effective)
        .map(|((page, inherited), boxes)| {
            let obj = doc.get(*page);
            let d = obj.as_dict().cloned().unwrap_or_default();
            let entry = |k: &[u8], inheritable: bool| if inheritable { d.get(k).or_else(|| inherited.get(k)) } else { d.get(k) };
            let media_key = entry(b"MediaBox", true).is_some();
            let media_set = rect_of(entry(b"MediaBox", true), doc);
            let media = media_set.unwrap_or([0.0, 0.0, 612.0, 792.0]);
            let crop_key = entry(b"CropBox", true).is_some();
            let crop_set = rect_of(entry(b"CropBox", true), doc).and_then(|c| clip(c, media));
            let child = |k: &[u8]| rect_of(entry(k, false), doc).and_then(|c| clip(c, media));
            let (bleed, trim, art) = (child(b"BleedBox"), child(b"TrimBox"), child(b"ArtBox"));
            let present =
                [media_key, crop_key, entry(b"BleedBox", false).is_some(), entry(b"TrimBox", false).is_some(), entry(b"ArtBox", false).is_some()];
            let explicit = [media_set.is_some(), crop_set.is_some(), bleed.is_some(), trim.is_some(), art.is_some()];
            let mut ignored = [false; 5];
            for (i, flag) in ignored.iter_mut().enumerate() {
                *flag = present[i] && !explicit[i];
            }
            PageBoxReport { boxes, explicit, ignored, rotate: resolved_rotation(doc, inherited).rem_euclid(360) }
        })
        .collect())
}

/// The bleed, trim and art boxes each page sets itself, clipped to the media box; `None` where
/// the page leaves the box to its default (the crop box). These are what Show art, trim and
/// bleed boxes draws: a default box is the crop box, the page's own edge.
pub fn defined_page_boxes(doc: &Document) -> Result<Vec<[Option<[f64; 4]>; 3]>, OrganizeError> {
    Ok(walk(doc)?
        .iter()
        .map(|(page, inherited)| {
            let obj = doc.get(*page);
            let d = obj.as_dict().cloned().unwrap_or_default();
            let media = rect_of(d.get(b"MediaBox").or_else(|| inherited.get(b"MediaBox")), doc).unwrap_or([0.0, 0.0, 612.0, 792.0]);
            // Bleed, trim and art boxes are not inheritable (ISO 32000-2 table 31).
            let own = |k: &[u8]| rect_of(d.get(k), doc).map(|c| intersect(c, media)).filter(|c| c[2] > c[0] && c[3] > c[1]);
            [own(b"BleedBox"), own(b"TrimBox"), own(b"ArtBox")]
        })
        .collect())
}

/// Set a box on `pages` (0-based). Margins apply to each page's own media box.
pub fn set_page_box(doc: &mut Document, pages: &[usize], which: PageBox, spec: BoxSpec) -> Result<(), OrganizeError> {
    let all = walk(doc)?;
    check(pages, all.len())?;
    let boxes = page_boxes(doc)?;
    let bad = |m: &str| OrganizeError::InvalidBox(m.to_string());
    if which == PageBox::Media && spec == BoxSpec::Remove {
        return Err(bad("the media box can't be removed"));
    }
    // Validate every page first so a failure changes nothing.
    let mut plan = Vec::new();
    for &i in pages {
        let media = boxes[i][0];
        let rect = match spec {
            BoxSpec::Remove => None,
            BoxSpec::Rect(r) => {
                if !r.iter().all(|x| x.is_finite()) {
                    return Err(bad("the rectangle is not a number"));
                }
                let r = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])];
                Some(if which == PageBox::Media { r } else { intersect(r, media) })
            }
            BoxSpec::Margins(m) => {
                if !m.iter().all(|x| x.is_finite() && *x >= 0.0) {
                    return Err(bad("margins must be zero or more"));
                }
                Some([media[0] + m[0], media[1] + m[1], media[2] - m[2], media[3] - m[3]])
            }
        };
        if let Some(r) = rect {
            let (w, h) = (r[2] - r[0], r[3] - r[1]);
            if !w.is_finite() || !h.is_finite() {
                return Err(bad("the rectangle is not a number"));
            }
            if w < 1.0 || h < 1.0 {
                return Err(bad(&format!("page {} would be smaller than a point", i + 1)));
            }
        }
        plan.push((i, all[i].0, rect, media));
    }
    for &(_, page, rect, _) in &plan {
        doc.update_dict(page, |d| match rect {
            Some(r) => d.set(which.key().to_vec(), Object::Array(r.iter().map(|v| Object::Real(*v)).collect())),
            None => {
                d.remove(which.key());
            }
        })?;
    }
    if spec == BoxSpec::Remove && which == PageBox::Crop {
        // An inherited crop box from an ancestor `/Pages` node would come back after removal:
        // pin the page's media box explicitly only when an ancestor still supplies a valid CropBox.
        let after = walk(doc)?;
        for &(i, page, _, media) in &plan {
            if after.get(i).and_then(|(_, inh)| rect_of(inh.get(b"CropBox"), doc)).is_some() {
                doc.update_dict(page, |d| d.set(b"CropBox".to_vec(), Object::Array(media.iter().map(|v| Object::Real(*v)).collect())))?;
            }
        }
    }
    Ok(())
}
