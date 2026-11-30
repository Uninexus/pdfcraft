//! Prepare a form ▸ automatic field detection: find where a printed form expects answers —
//! underscore runs, rules (horizontal lines), empty boxes, rows of comb cells, small squares and
//! rows or columns of small circles — and name each new field from the label next to it.
//!
//! [`detect`] is a pure function over the page's words and drawn shapes; [`page_shapes`] reads
//! the shapes from a page's content, [`raster::shapes`] from a picture of the page (a scan).

use pdfcraft_content::{Matrix, Pieces};
use pdfcraft_cos::{DecodeBudget, Document, Object};

pub mod raster;

/// A piece of text on the page, in user space.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// [x0, y0, x1, y1], y up.
    pub rect: [f64; 4],
}

/// Shapes drawn on the page, in user space: axis-aligned rectangle paths, horizontal segments
/// and small outlined circles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shapes {
    pub boxes: Vec<[f64; 4]>,
    pub rules: Vec<[f64; 4]>,
    /// The bounding squares of outlined (stroked) circles the size of a button.
    pub circles: Vec<[f64; 4]>,
}

/// What detection proposes.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    CheckBox,
    /// A row of touching cells, one character each: a text field with the comb flag and
    /// `cells` as its character limit.
    Comb {
        cells: usize,
    },
    /// One button of a radio group; the candidates of a group share [`Candidate::name`].
    Radio {
        /// The value the group takes when this button is chosen.
        export: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub kind: Kind,
    pub rect: [f64; 4],
    /// From the nearby label, made a valid field name.
    pub name: String,
}

/// The most points a subpath may have and still be read as a rectangle: its four corners plus
/// points along its sides (#2942: a cell drawn with a midpoint on each vertical side).
const MAX_RECT_POINTS: usize = 16;

/// Maximum rectangle inputs examined for combs and boxes, and maximum combined drawn/existing
/// rectangle inputs examined for check-box labels. Count inputs before filtering or deduplication:
/// repeated or irrelevant rectangles must not defeat the bound on pairwise comparisons.
pub const MAX_DETECTION_BOXES: usize = 2000;

/// Most circles grouped into radio buttons on one page, in input order.
const MAX_DETECTION_CIRCLES: usize = 500;

/// Most curves of a subpath still read as a circle.
const MAX_CIRCLE_ARCS: usize = 8;

/// Graphics states saved (`q`) and kept at once while detecting; deeper saves are counted, not kept.
const MAX_SAVES: usize = 256;

/// The graphics states a page saves (`q`) as detection follows its matrix: at most [`MAX_SAVES`]
/// kept, deeper ones counted so each `Q` still closes its own. Of those not kept: the matrix when
/// the first was made, which closing the last restores; the shallowest a `cm` changed the matrix
/// in; and whether a `Q` has closed that one, so the matrix isn't known until the last closes.
struct Saves {
    kept: Vec<Matrix>,
    lost: usize,
    lost_base: Matrix,
    moved_at: usize,
    unknown: bool,
}

impl Default for Saves {
    fn default() -> Self {
        Saves { kept: Vec::new(), lost: 0, lost_base: Matrix::IDENTITY, moved_at: usize::MAX, unknown: false }
    }
}

impl Saves {
    fn save(&mut self, ctm: Matrix) {
        if self.kept.len() < MAX_SAVES && self.lost == 0 {
            self.kept.push(ctm);
        } else {
            if self.lost == 0 {
                self.lost_base = ctm;
            }
            self.lost = self.lost.saturating_add(1);
        }
    }

    fn restore(&mut self, ctm: &mut Matrix) {
        if self.lost == 0 {
            *ctm = self.kept.pop().unwrap_or(*ctm);
            return;
        }
        self.lost -= 1;
        if self.lost == 0 {
            (*ctm, self.moved_at, self.unknown) = (self.lost_base, usize::MAX, false);
        } else if self.lost < self.moved_at {
            self.unknown = true;
        }
    }

    /// A `cm` changed the matrix at the current depth.
    fn moved(&mut self) {
        if self.lost > 0 {
            self.moved_at = self.moved_at.min(self.lost);
        }
    }
}

/// The rectangles and horizontal segments a page draws (stroked or filled), in user space.
#[derive(Default)]
struct DetectionPath {
    points: Vec<[f64; 2]>,
    rules: Vec<[f64; 4]>,
    complex: bool,
    closed: bool,
    /// The end of each curve, and the box of all curve points, to know a circle by.
    arcs: Vec<[f64; 2]>,
    arc_bounds: Option<[f64; 4]>,
    /// A straight side (or too many curves): not a circle.
    not_round: bool,
}

impl DetectionPath {
    fn finish(&mut self, paths: &mut Vec<Self>) {
        let path = std::mem::take(self);
        if !path.rules.is_empty() || (!path.complex && path.points.len() >= 4) || path.arcs.len() >= 3 {
            paths.push(path);
        }
    }

    /// Record one curve from `from` through `controls` to `end`.
    fn curve(&mut self, from: [f64; 2], controls: &[[f64; 2]], end: [f64; 2]) {
        if self.points.is_empty() {
            self.points.push(from);
        }
        if self.arcs.len() >= MAX_CIRCLE_ARCS {
            self.not_round = true;
            return;
        }
        self.arcs.push(end);
        for p in controls.iter().chain([&from, &end]) {
            let b = self.arc_bounds.get_or_insert([p[0], p[1], p[0], p[1]]);
            *b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
    }

    /// The bounding square of a closed path of curves that is a circle the size of a button
    /// (5 to 20 points): every point the curves pass through lies on the circle.
    fn circle(&self) -> Option<[f64; 4]> {
        if self.not_round || !(3..=MAX_CIRCLE_ARCS).contains(&self.arcs.len()) {
            return None;
        }
        let (&start, &end, bounds) = (self.points.first()?, self.arcs.last()?, self.arc_bounds?);
        let (w, h) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
        if !(5.0..=20.0).contains(&w) || !(5.0..=20.0).contains(&h) || (w / h - 1.0).abs() > 0.15 {
            return None;
        }
        if !(self.closed || ((start[0] - end[0]).abs() < 0.5 && (start[1] - end[1]).abs() < 0.5)) {
            return None;
        }
        let (cx, cy) = ((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0);
        let on_it = |p: &[f64; 2]| {
            let r = ((p[0] - cx) / (w / 2.0)).hypot((p[1] - cy) / (h / 2.0));
            (r - 1.0).abs() < 0.1
        };
        self.arcs.iter().chain([&start]).all(on_it).then_some(bounds)
    }

    fn rectangle(&self, implicitly_closed: bool) -> Option<[f64; 4]> {
        if self.complex {
            return None;
        }
        if self.points.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
        let mut points = self.points.clone();
        let repeated_end = points.len() > 1 && near(points[0], *points.last()?);
        if repeated_end {
            points.pop();
        }
        if !(self.closed || implicitly_closed || repeated_end) {
            return None;
        }
        // A point on a straight side, between its neighbours, doesn't change the shape: drop it,
        // so a cell drawn with a midpoint on a side is the rectangle it looks like (#2942). A
        // point that turns back along the side is not between its neighbours and stays, so a
        // path that doubles back is still not a rectangle.
        let between = |a: f64, m: f64, b: f64| a.min(b) - 1e-6 <= m && m <= a.max(b) + 1e-6;
        let mut i = 0;
        while points.len() > 4 && i < points.len() {
            let n = points.len();
            let (Some(&a), Some(&m), Some(&b)) = (points.get((i + n - 1) % n), points.get(i), points.get((i + 1) % n)) else { break };
            let on_row = (a[1] - m[1]).abs() < 1e-6 && (m[1] - b[1]).abs() < 1e-6 && between(a[0], m[0], b[0]);
            let on_column = (a[0] - m[0]).abs() < 1e-6 && (m[0] - b[0]).abs() < 1e-6 && between(a[1], m[1], b[1]);
            if on_row || on_column {
                points.remove(i);
                i = 0;
            } else {
                i += 1;
            }
        }
        if points.len() != 4 {
            return None;
        }
        let mut horizontal = [false; 4];
        for i in 0..4 {
            let (a, b) = (points[i], points[(i + 1) % 4]);
            let h = (a[1] - b[1]).abs() < 1e-6;
            let v = (a[0] - b[0]).abs() < 1e-6;
            if h == v {
                return None; // Diagonal or zero-length edge.
            }
            horizontal[i] = h;
        }
        if (0..4).any(|i| horizontal[i] == horizontal[(i + 1) % 4]) {
            return None;
        }
        Some([
            points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
            points.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
        ])
    }
}

/// The shapes page `page`'s content draws, its streams decoded within one page's allowance
/// ([`DecodeBudget::page`]), however often `/Contents` lists the same stream.
pub fn page_shapes(doc: &Document, page: usize) -> Shapes {
    shapes_within(doc, page, &mut DecodeBudget::page())
}

/// [`page_shapes`], decoding against `budget`: a stream `/Contents` lists again is charged again,
/// and one past what is left reads as empty.
pub(crate) fn shapes_within(doc: &Document, page: usize, budget: &mut DecodeBudget) -> Shapes {
    let mut out = Shapes::default();
    let Some(p) = pdfcraft_model::pages(doc).into_iter().nth(page) else { return out };
    let list: Vec<Object> = match p.dict.get(b"Contents").map(|c| doc.resolve(c)) {
        Some(c) => match &*c {
            Object::Array(a) => a.clone(),
            Object::Stream(_) => vec![p.dict.get(b"Contents").cloned().unwrap_or(Object::Null)],
            _ => Vec::new(),
        },
        None => Vec::new(),
    };
    let mut pieces = Vec::new();
    for o in list {
        if let Object::Stream(s) = &*doc.resolve(&o) {
            pieces.push(budget.decode(s).unwrap_or_default());
        }
    }
    let mut ctm = Matrix::IDENTITY;
    let mut saves = Saves::default();
    let mut path_boxes: Vec<[f64; 4]> = Vec::new();
    let mut subpaths: Vec<DetectionPath> = Vec::new();
    let mut path = DetectionPath::default();
    let mut cur: Option<[f64; 2]> = None;
    let joined = Pieces::join(&pieces);
    drop(pieces);
    // An operator at a time: dense content (`n n n …`) parsed whole holds about 80 bytes for each
    // byte it decoded.
    for op in pdfcraft_content::ops(joined.data()) {
        match op.op.as_slice() {
            b"q" => saves.save(ctm),
            b"Q" => saves.restore(&mut ctm),
            b"cm" => {
                if let Some(m) = op.nums::<6>() {
                    ctm = Matrix(m).then(&ctm);
                    saves.moved();
                }
            }
            // Painted where the matrix isn't known: dropped, as `n` drops a path.
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" if saves.unknown => {
                path_boxes.clear();
                subpaths.clear();
                path = DetectionPath::default();
                cur = None;
            }
            b"re" => {
                path.finish(&mut subpaths);
                if let Some([x, y, w, h]) = op.nums::<4>() {
                    path_boxes.push(ctm.bbox([x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)]));
                    let (x, y) = ctm.apply(x, y);
                    cur = Some([x, y]);
                    path.complex = true;
                    path.points.push([x, y]);
                }
            }
            b"m" => {
                path.finish(&mut subpaths);
                cur = op.nums::<2>().map(|[x, y]| {
                    let (a, b) = ctm.apply(x, y);
                    [a, b]
                });
                if let Some(p) = cur {
                    path.points.push(p);
                }
            }
            b"l" => {
                if let (Some(a), Some([x, y])) = (cur, op.nums::<2>()) {
                    // Continuing after closepath is not a single four-edge rectangle.
                    if path.closed {
                        path.complex = true;
                    }
                    let (bx, by) = ctm.apply(x, y);
                    let b = [bx, by];
                    if (a[0] - b[0]).abs() > 0.5 || (a[1] - b[1]).abs() > 0.5 {
                        path.not_round = true;
                    }
                    if !path.complex {
                        if path.points.len() > MAX_RECT_POINTS {
                            path.complex = true;
                        } else {
                            if path.points.is_empty() {
                                path.points.push(a);
                            }
                            path.points.push(b);
                        }
                    }
                    if (a[1] - b[1]).abs() < 0.5 && (a[0] - b[0]).abs() > 1.0 {
                        path.rules.push([a[0].min(b[0]), a[1], a[0].max(b[0]), a[1]]);
                    }
                    cur = Some(b);
                }
            }
            b"c" | b"v" | b"y" => {
                path.complex = true;
                let user = |x: f64, y: f64| {
                    let (x, y) = ctm.apply(x, y);
                    [x, y]
                };
                // The control points given, then the end.
                let drawn = if op.op.as_slice() == b"c" {
                    op.nums::<6>().map(|v| (vec![user(v[0], v[1]), user(v[2], v[3])], user(v[4], v[5])))
                } else {
                    op.nums::<4>().map(|v| (vec![user(v[0], v[1])], user(v[2], v[3])))
                };
                if let Some((controls, end)) = drawn {
                    if let Some(from) = cur {
                        path.curve(from, &controls, end);
                    }
                    cur = Some(end);
                }
            }
            b"h" => {
                path.closed = true;
                cur = path.points.first().copied().or(cur);
            }
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                if matches!(op.op.as_slice(), b"s" | b"b" | b"b*") {
                    path.closed = true;
                }
                path.finish(&mut subpaths);
                let filled = !matches!(op.op.as_slice(), b"S" | b"s");
                // A circle only filled is a bullet, not a button to fill in.
                let stroked = !matches!(op.op.as_slice(), b"f" | b"F" | b"f*");
                let mut path_rules = Vec::new();
                for subpath in subpaths.drain(..) {
                    if stroked && let Some(circle) = subpath.circle() {
                        out.circles.push(circle);
                    } else if let Some(rect) = subpath.rectangle(filled) {
                        path_boxes.push(rect);
                    } else {
                        path_rules.extend(subpath.rules);
                    }
                }
                for r in path_boxes.drain(..) {
                    // A very flat filled rectangle is a rule.
                    if r[3] - r[1] < 1.5 && r[2] - r[0] > 1.0 {
                        out.rules.push([r[0], (r[1] + r[3]) / 2.0, r[2], (r[1] + r[3]) / 2.0]);
                    } else {
                        out.boxes.push(r);
                    }
                }
                out.rules.append(&mut path_rules);
                cur = None;
            }
            b"n" => {
                path_boxes.clear();
                subpaths.clear();
                path = DetectionPath::default();
                cur = None;
            }
            _ => {}
        }
    }
    out
}

fn mid(r: [f64; 4]) -> f64 {
    (r[1] + r[3]) / 2.0
}

/// A label's words made into a field name: letters, digits and spaces, no trailing colon.
fn clean(label: &str) -> String {
    let s: String = label.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '/' { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars().take(40).collect::<String>().trim().to_string()
}

/// The label for a text field at `rect`: the words to its left on the same line, else the words
/// just above it.
fn label_for(words: &[Word], rect: [f64; 4]) -> String {
    let h = (rect[3] - rect[1]).max(8.0);
    let same_line = |w: &Word| (mid(w.rect) - mid(rect)).abs() < h.max(10.0) * 0.7;
    let mut left: Vec<&Word> = words.iter().filter(|w| same_line(w) && w.rect[2] <= rect[0] + 1.0 && rect[0] - w.rect[2] < 250.0).collect();
    left.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    // The words that end nearest the field, back to a wide gap.
    let mut picked: Vec<&str> = Vec::new();
    let mut x = rect[0];
    for w in left.iter().rev() {
        if x - w.rect[2] > 24.0 && !picked.is_empty() {
            break;
        }
        if w.text.chars().all(|c| c == '_') {
            break;
        }
        picked.insert(0, w.text.as_str());
        x = w.rect[0];
    }
    let l = clean(&picked.join(" "));
    if !l.is_empty() {
        return l;
    }
    // Above: the nearest line of words over the field's left part.
    let above: Vec<&Word> = words
        .iter()
        .filter(|w| w.rect[1] >= rect[3] - 1.0 && w.rect[1] - rect[3] < 24.0 && w.rect[0] < rect[2] && w.rect[2] > rect[0] - 4.0)
        .collect();
    let Some(line) = above.iter().map(|w| mid(w.rect)).min_by(f64::total_cmp) else { return String::new() };
    let mut on: Vec<&&Word> = above.iter().filter(|w| (mid(w.rect) - line).abs() < 3.0).collect();
    on.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    clean(&on.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))
}

/// Sort items into reading order: top to bottom (rows within 8 pt of the row's first), left to right.
fn sort_reading_order<T>(mut items: Vec<T>, rect_of: impl Fn(&T) -> [f64; 4]) -> Vec<T> {
    items.sort_by(|a, b| mid(rect_of(b)).total_cmp(&mid(rect_of(a))));
    let mut rows = Vec::with_capacity(items.len());
    let (mut row, mut start) = (0usize, f64::INFINITY);
    for item in &items {
        if start - mid(rect_of(item)) > 8.0 {
            row += 1;
            start = mid(rect_of(item));
        }
        rows.push(row);
    }
    let mut keyed: Vec<(usize, T)> = rows.into_iter().zip(items).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(rect_of(&a.1)[0].total_cmp(&rect_of(&b.1)[0])));
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// The label for a check box at `rect`: the nearer unclaimed phrase on the same line (to its
/// right or to its left), without crossing or stealing a phrase that sits closer to an adjacent
/// check box on the line.
fn checkbox_label(words: &[Word], rect: [f64; 4], boxes: &[[f64; 4]], used: &mut std::collections::HashSet<usize>) -> String {
    let h = (rect[3] - rect[1]).max(8.0);
    let same_line_word = |r: [f64; 4]| (mid(r) - mid(rect)).abs() < h.max(10.0) * 0.7;
    let same_line_box = |b: [f64; 4]| {
        #[cfg(test)]
        work_bound_tests::record_comparison();
        (mid(b) - mid(rect)).abs() < h.max(b[3] - b[1]).max(10.0) * 0.7
    };
    let has_content = |w: &Word| !clean(&w.text).is_empty();
    let prev_box_x2 =
        boxes.iter().copied().filter(|b| *b != rect && same_line_box(*b) && b[2] <= rect[0] + 1.0).map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
    let next_box_x0 =
        boxes.iter().copied().filter(|b| *b != rect && same_line_box(*b) && b[0] >= rect[2] - 1.0).map(|b| b[0]).fold(f64::INFINITY, f64::min);

    let mut left_words: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !used.contains(i) && same_line_word(w.rect) && w.rect[2] <= rect[0] + 1.0 && rect[0] - w.rect[2] < 200.0 && w.rect[0] >= prev_box_x2 - 1.0
        })
        .collect();
    left_words.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let mut left_picked: Vec<(usize, &Word)> = Vec::new();
    let mut x = rect[0];
    let mut has_word = false;
    for (i, w) in left_words.into_iter().rev() {
        if x - w.rect[2] > 24.0 || w.text.chars().all(|c| c == '_') || (has_word && w.text.trim_end().ends_with(':')) {
            break;
        }
        has_word |= has_content(w);
        left_picked.push((i, w));
        x = w.rect[0];
    }
    left_picked.reverse();
    let left_candidate = match (left_picked.iter().find(|(_, w)| has_content(w)), left_picked.iter().rev().find(|(_, w)| has_content(w))) {
        (Some((_, first)), Some((_, last))) => {
            let text = clean(&left_picked.iter().map(|(_, w)| w.text.as_str()).collect::<Vec<_>>().join(" "));
            let gap = (rect[0] - last.rect[2]).max(0.0);
            let prev_gap = (first.rect[0] - prev_box_x2).max(0.0);
            let colon = left_picked.last().is_some_and(|(_, w)| w.text.trim_end().ends_with(':')) || last.text.trim_end().ends_with(':');
            (!text.is_empty() && gap <= prev_gap).then_some((text, gap, colon, left_picked))
        }
        _ => None,
    };

    let mut right_words: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !used.contains(i) && same_line_word(w.rect) && w.rect[0] >= rect[2] - 1.0 && w.rect[0] - rect[2] < 200.0 && w.rect[2] <= next_box_x0 + 1.0
        })
        .collect();
    right_words.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let mut right_picked: Vec<(usize, &Word)> = Vec::new();
    let mut x = rect[2];
    let mut has_word = false;
    for (i, w) in right_words {
        if w.rect[0] - x > 24.0 || w.text.chars().all(|c| c == '_') || (has_word && (next_box_x0 - w.rect[2]).max(0.0) < w.rect[0] - x) {
            break;
        }
        has_word |= has_content(w);
        right_picked.push((i, w));
        x = w.rect[2];
    }
    let right_candidate = match (right_picked.iter().find(|(_, w)| has_content(w)), right_picked.iter().rev().find(|(_, w)| has_content(w))) {
        (Some((_, first)), Some((_, last))) => {
            let text = clean(&right_picked.iter().map(|(_, w)| w.text.as_str()).collect::<Vec<_>>().join(" "));
            let gap = (first.rect[0] - rect[2]).max(0.0);
            let next_gap = (next_box_x0 - last.rect[2]).max(0.0);
            (!text.is_empty() && gap <= next_gap).then_some((text, gap, next_gap, right_picked))
        }
        _ => None,
    };

    let chosen = match (left_candidate, right_candidate) {
        (Some((lt, l_gap, colon, l_words)), Some((rt, r_gap, next_gap, r_words))) => {
            let pick_left = !colon && (l_gap < r_gap || (next_gap <= 24.0 && l_gap <= r_gap));
            if pick_left { Some((lt, l_words)) } else { Some((rt, r_words)) }
        }
        (Some((lt, _, _, l_words)), None) => Some((lt, l_words)),
        (None, Some((rt, _, _, r_words))) => Some((rt, r_words)),
        (None, None) => None,
    };
    if let Some((text, picked)) = chosen {
        for (i, _) in picked {
            used.insert(i);
        }
        text
    } else {
        String::new()
    }
}

/// Rows of two or more touching cells of one size, as (the row's rect, cell count). Two is
/// enough: dates split into day and month groups of two cells. Cells are square or taller
/// than wide; an empty table of wider cells is not a comb.
fn combs(boxes: &[[f64; 4]]) -> Vec<([f64; 4], usize)> {
    // A repeated box adds nothing to a row, but every repeat would be searched against every cell.
    let mut seen = std::collections::HashSet::new();
    let cells: Vec<[f64; 4]> = boxes
        .iter()
        .copied()
        .filter(|r| {
            let (w, h) = (r[2] - r[0], r[3] - r[1]);
            (5.0..=30.0).contains(&w) && (8.0..=40.0).contains(&h) && w <= h * 1.2
        })
        .filter(|r| seen.insert(r.map(f64::to_bits)))
        .collect();
    // `b` comes right after `a` in a row: same size, its left edge on a's right edge.
    let follows = |a: &[f64; 4], b: &[f64; 4]| {
        #[cfg(test)]
        work_bound_tests::record_comparison();
        (b[0] - a[2]).abs() <= 1.0 && (b[1] - a[1]).abs() <= 0.5 && (b[3] - a[3]).abs() <= 0.5 && ((b[2] - b[0]) - (a[2] - a[0])).abs() <= 0.5
    };
    let mut out = Vec::new();
    for first in &cells {
        if cells.iter().any(|a| follows(a, first)) {
            continue;
        }
        let (mut last, mut n) = (first, 1usize);
        // Each step moves at least 4 pt right, so this ends; the bound is for safety.
        while let Some(b) = cells.iter().find(|b| follows(last, b))
            && n < cells.len()
        {
            last = b;
            n += 1;
        }
        if n >= 2 {
            out.push(([first[0], first[1], last[2], first[3]], n));
        }
    }
    out
}

/// A balanced bounding-volume tree indexes *all* existing widgets, independently of the
/// proposal/label budget. Far-away widgets can be excluded together instead of rescanning
/// the entire page for each proposal. Construction is O(n log n), with logarithmic depth.
struct WidgetIndex {
    bounds: [f64; 4],
    contents: WidgetContents,
}

enum WidgetContents {
    Leaf(Box<[[f64; 4]]>),
    Branch(Box<WidgetIndex>, Box<WidgetIndex>),
}

fn rectangles_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    #[cfg(test)]
    work_bound_tests::record_comparison();
    a[0] < b[2] - 1.0 && b[0] < a[2] - 1.0 && a[1] < b[3] - 1.0 && b[1] < a[3] - 1.0
}

impl WidgetIndex {
    fn new(rects: &[[f64; 4]]) -> Option<Self> {
        // A NaN makes the exact overlap predicate false. Infinities and inverted boxes are
        // retained: pruning uses normalized bounds, but leaves preserve original geometry.
        let mut rects: Vec<_> = rects.iter().copied().filter(|r| !r.iter().any(|x| x.is_nan())).collect();
        Self::build(&mut rects, 0)
    }

    fn build(rects: &mut [[f64; 4]], depth: usize) -> Option<Self> {
        let first = rects.first()?;
        let mut bounds = [first[0].min(first[2]), first[1].min(first[3]), first[0].max(first[2]), first[1].max(first[3])];
        for r in rects.iter().skip(1) {
            bounds = [bounds[0].min(r[0]).min(r[2]), bounds[1].min(r[1]).min(r[3]), bounds[2].max(r[0]).max(r[2]), bounds[3].max(r[1]).max(r[3])];
        }
        let contents = if rects.len() <= 8 {
            WidgetContents::Leaf(rects.to_vec().into_boxed_slice())
        } else {
            let axis = depth % 2;
            let mid = rects.len() / 2;
            rects.select_nth_unstable_by(mid, |a, b| a[axis].total_cmp(&b[axis]));
            let (left, right) = rects.split_at_mut(mid);
            WidgetContents::Branch(Box::new(Self::build(left, depth + 1)?), Box::new(Self::build(right, depth + 1)?))
        };
        Some(Self { bounds, contents })
    }

    fn overlaps(&self, rect: [f64; 4], remaining: &mut usize) -> bool {
        // Spatial indexes can degenerate on adversarial geometry. Exhaustion suppresses
        // the unverified proposal, rather than overlooking any existing widget exclusion.
        if *remaining == 0 {
            return true;
        }
        *remaining -= 1;
        #[cfg(test)]
        work_bound_tests::record_index_visit();
        if !rectangles_overlap(self.bounds, rect) {
            return false;
        }
        match &self.contents {
            WidgetContents::Leaf(rects) => rects.iter().any(|r| {
                if *remaining == 0 {
                    return true;
                }
                *remaining -= 1;
                rectangles_overlap(*r, rect)
            }),
            WidgetContents::Branch(left, right) => left.overlaps(rect, remaining) || right.overlaps(rect, remaining),
        }
    }
}

/// One button of a radio group before the group has its final name.
struct Button {
    rect: [f64; 4],
    export: String,
}

/// A radio group found on a page: its name (the question, possibly empty), its buttons, and the
/// indexes of the label words it used.
type FoundGroup = (String, Vec<Button>, Vec<usize>);

/// The words on `line_of`'s line from `from` rightwards up to `to`, back to a wide gap, with
/// their indexes.
fn words_after(words: &[Word], line_of: [f64; 4], from: f64, to: f64) -> (String, Vec<usize>) {
    let h = (line_of[3] - line_of[1]).max(10.0);
    let mut on: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| (mid(w.rect) - mid(line_of)).abs() < h * 0.7 && w.rect[0] >= from - 1.0 && w.rect[2] <= to + 1.0)
        .collect();
    on.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let (mut text, mut used, mut x) = (Vec::new(), Vec::new(), from);
    for (i, w) in on {
        if w.rect[0] - x > 24.0 || w.text.chars().all(|c| c == '_') {
            break;
        }
        text.push(w.text.as_str());
        used.push(i);
        x = w.rect[2];
    }
    (clean(&text.join(" ")), used)
}

/// Circles of one size in a row (or, with `column`, under one another), two or more to a set.
/// Marks what it takes in `taken`.
fn circle_sets(circles: &[[f64; 4]], column: bool, taken: &mut std::collections::HashSet<usize>) -> Vec<Vec<[f64; 4]>> {
    let size = |r: [f64; 4]| r[2] - r[0];
    let center = |r: [f64; 4]| (r[0] + r[2]) / 2.0;
    let mut sets = Vec::new();
    for (first, &start) in circles.iter().enumerate() {
        if taken.contains(&first) {
            continue;
        }
        let mut members = vec![(first, start)];
        let mut last = start;
        for (i, &c) in circles.iter().enumerate().skip(first + 1) {
            let next = if column {
                (center(c) - center(last)).abs() < 2.0 && c[3] <= last[1] + 1.0 && last[1] - c[3] < 20.0
            } else {
                (mid(c) - mid(last)).abs() < 3.0 && c[0] >= last[2] && c[0] - last[2] < 200.0
            };
            if next && !taken.contains(&i) && (size(c) - size(start)).abs() < 2.0 {
                members.push((i, c));
                last = c;
            }
        }
        if members.len() >= 2 {
            taken.extend(members.iter().map(|(i, _)| *i));
            sets.push(members.into_iter().map(|(_, c)| c).collect());
        }
    }
    sets
}

/// The label of each button of a set. Labels follow their buttons; only when one button has none
/// after it do they all come before.
fn button_labels(words: &[Word], circles: &[[f64; 4]], column: bool) -> Vec<(String, Vec<usize>)> {
    let after: Vec<(String, Vec<usize>)> = circles
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let end = circles.get(i + 1).filter(|_| !column).map_or(c[2] + 200.0, |n| n[0]);
            words_after(words, *c, c[2], end)
        })
        .collect();
    if after.iter().all(|(l, _)| !l.is_empty()) {
        return after;
    }
    circles
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let start = i.checked_sub(1).and_then(|p| circles.get(p)).filter(|_| !column).map_or(c[0] - 120.0, |p| p[2]);
            // The word next to the button: further ones belong to the question.
            words
                .iter()
                .enumerate()
                .filter(|(_, w)| (mid(w.rect) - mid(*c)).abs() < 7.0 && w.rect[2] <= c[0] + 1.0 && w.rect[0] >= start - 1.0)
                .max_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]))
                .map_or_else(Default::default, |(i, w)| (clean(&w.text), vec![i]))
        })
        .collect()
}

/// The question a set of buttons answers: to the left of the first on its line, else the line
/// above it.
fn group_question(words: &[Word], first: [f64; 4], used: &mut Vec<usize>) -> String {
    let h = (first[3] - first[1]).max(10.0);
    let mut left: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !used.contains(i) && (mid(w.rect) - mid(first)).abs() < h * 0.7 && w.rect[2] <= first[0] + 1.0 && first[0] - w.rect[2] < 250.0
        })
        .collect();
    left.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let (mut question, mut x) = (Vec::new(), first[0]);
    for (i, w) in left.into_iter().rev() {
        if (x - w.rect[2] > 24.0 && !question.is_empty()) || w.text.chars().all(|c| c == '_') {
            break;
        }
        question.insert(0, w.text.as_str());
        used.push(i);
        x = w.rect[0];
    }
    let name = clean(&question.join(" "));
    if !name.is_empty() {
        return name;
    }
    words
        .iter()
        .filter(|w| w.rect[1] >= first[3] - 1.0 && w.rect[1] - first[3] < 24.0 && (w.rect[0] - first[0]).abs() < 40.0)
        .min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]).then(a.rect[0].total_cmp(&b.rect[0])))
        .map(|w| words_after(words, w.rect, w.rect[0], f64::INFINITY).0)
        .unwrap_or_default()
}

/// Group circles into radio buttons: two or more of one size in a row, then, of those left, two
/// or more under one another. A circle on its own is left alone.
fn radio_groups(words: &[Word], circles: &[[f64; 4]]) -> Vec<FoundGroup> {
    let mut unique: Vec<[f64; 4]> = Vec::new();
    for c in circles.iter().take(MAX_DETECTION_CIRCLES) {
        // The same circle drawn twice (a fill, then its outline) is one button.
        if !unique.iter().any(|u| rectangles_overlap(*u, *c)) {
            unique.push(*c);
        }
    }
    let unique = sort_reading_order(unique, |r| *r);
    let mut taken = std::collections::HashSet::new();
    let mut sets: Vec<(bool, Vec<[f64; 4]>)> = Vec::new();
    for column in [false, true] {
        sets.extend(circle_sets(&unique, column, &mut taken).into_iter().map(|s| (column, s)));
    }
    sets.into_iter()
        .map(|(column, circles)| {
            let labels = button_labels(words, &circles, column);
            let mut used: Vec<usize> = labels.iter().flat_map(|(_, u)| u.iter().copied()).collect();
            let mut exports = std::collections::HashSet::new();
            let buttons: Vec<Button> = circles
                .iter()
                .zip(labels)
                .enumerate()
                .map(|(i, (rect, (label, _)))| {
                    let base = if label.is_empty() || label == "Off" { format!("Choice{}", i + 1) } else { label };
                    let (mut export, mut n) = (base.clone(), 1);
                    while !exports.insert(export.clone()) {
                        n += 1;
                        export = format!("{base} {n}");
                    }
                    Button { rect: *rect, export }
                })
                .collect();
            let name = circles.first().map(|first| group_question(words, *first, &mut used)).unwrap_or_default();
            (name, buttons, used)
        })
        .collect()
}

/// A name no field has yet: the label (numbered when taken), or `base`1, `base`2, … without one.
fn unique_name(label: &str, base: &str, used: &mut std::collections::HashSet<String>) -> String {
    let base = if label.is_empty() { base } else { label };
    let mut name = if label.is_empty() { format!("{base}1") } else { base.to_string() };
    let mut n = 1;
    while used.contains(&name) {
        n += 1;
        name = format!("{base}{n}");
    }
    used.insert(name.clone());
    name
}

/// The fewest dots in a row that make a dotted leader a blank; an ellipsis character is three.
pub const MIN_LEADER_DOTS: usize = 8;

/// How many dots `text` is, when it is dots and ellipses only.
pub fn leader_dots(text: &str) -> Option<usize> {
    text.chars().try_fold(0usize, |n, c| match c {
        '.' => Some(n.saturating_add(1)),
        '\u{2026}' => Some(n.saturating_add(3)),
        _ => None,
    })
}

/// A price: money, or a number with two decimals.
fn is_price(text: &str) -> bool {
    let t = text.trim_matches(|c: char| matches!(c, '(' | ')' | '*' | '.' | ','));
    let money = t.strip_prefix(['$', '\u{20ac}', '\u{a3}']);
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == ',');
    money.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        || t.rsplit_once('.').is_some_and(|(whole, cents)| digits(whole) && cents.len() == 2 && digits(cents))
}

/// A page number, which a contents list puts after its leader.
fn is_page_number(text: &str) -> bool {
    let t = text.trim_end_matches('.');
    // A comma typed against the leader ("........,20__") is punctuation, not a page.
    let number = t.starts_with(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '-'));
    // "A-3", an appendix page.
    let lettered = t.split_once('-').is_some_and(|(a, b)| a.len() == 1 && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()));
    let roman = !t.is_empty() && t.chars().all(|c| matches!(c, 'i' | 'v' | 'x'));
    number || lettered || roman
}

/// Whether the dots `leader` lead to a price, or to a page number that ends their line, and so
/// are no blank. `words` are the page's.
fn leads_to_a_number(words: &[Word], leader: &Word) -> bool {
    let h = (leader.rect[3] - leader.rect[1]).max(8.0);
    let after = |from: f64| {
        words
            .iter()
            .filter(|w| (mid(w.rect) - mid(leader.rect)).abs() < h * 0.7 && w.rect[0] >= from - 1.0)
            .min_by(|a, b| a.rect[0].total_cmp(&b.rect[0]))
    };
    after(leader.rect[2]).filter(|next| next.rect[0] - leader.rect[2] < 12.0).is_some_and(|next| {
        is_price(&next.text) || (is_page_number(&next.text) && after(next.rect[2] + 1.5).is_none_or(|w| w.rect[0] - next.rect[2] > 60.0))
    })
}

/// The least height of a field on a blank or a rule, in points.
const MIN_LINE_FIELD: f64 = 8.0;

/// `rect`, a field standing on a blank or a rule, stopped under the next one above it: on a
/// single-spaced form it would otherwise reach into that line's field, and only one of the two
/// would be proposed. `lines` are where such fields stand, as (left, right, bottom).
fn under_next_line(mut rect: [f64; 4], lines: &[(f64, f64, f64)]) -> [f64; 4] {
    // A line too close to leave room for a field is the same line (a double rule).
    let over = rect[1] + MIN_LINE_FIELD + 0.5;
    let above = lines.iter().filter(|(x0, x1, y)| *x0 < rect[2] && *x1 > rect[0] && *y >= over).map(|l| l.2).min_by(f64::total_cmp);
    if let Some(y) = above {
        rect[3] = rect[3].min(y - 0.5);
    }
    rect
}

/// Propose fields for a page. `existing` are the page's widget rectangles (no candidate
/// overlaps them); names are unique against `taken`.
///
/// Box detection considers only the first [`MAX_DETECTION_BOXES`] drawn rectangles in input
/// order, and check-box labelling considers at most that many drawn/existing rectangles combined.
/// Limits apply before pairwise comb/overlap/label work, not just to accepted candidates. This
/// heuristic can return a partial set on unusually complex pages, like raster shape detection;
/// the retained candidates are still returned in reading order. Every existing widget remains
/// an overlap exclusion, even when it falls outside the label-detection budget.
pub fn detect(words: &[Word], shapes: &Shapes, existing: &[[f64; 4]], taken: &[String]) -> Vec<Candidate> {
    // Bound the comb pass too: small squares qualify as comb cells, so limiting only the new
    // check-box loop would still leave quadratic work on all of a hostile page's rectangles.
    let boxes = shapes.boxes.get(..shapes.boxes.len().min(MAX_DETECTION_BOXES)).unwrap_or_default();
    let mut out: Vec<Candidate> = Vec::new();
    let overlaps = rectangles_overlap;
    let existing_index = WidgetIndex::new(existing);
    let mut existing_work = 64 * MAX_DETECTION_BOXES;
    let mut push = |kind: Kind, rect: [f64; 4], label: String, out: &mut Vec<Candidate>| {
        if existing_index.as_ref().is_some_and(|index| index.overlaps(rect, &mut existing_work)) || out.iter().any(|c| overlaps(c.rect, rect)) {
            return;
        }
        out.push(Candidate { kind, rect, name: label });
    };
    // Underscore runs and dotted leaders (blanks), and the other text (labels).
    let leader = |w: &Word| leader_dots(&w.text).is_some_and(|n| n >= MIN_LEADER_DOTS);
    let underscores = |w: &Word| w.text.len() >= 3 && w.text.chars().all(|c| c == '_');
    let (blanks, labels): (Vec<&Word>, Vec<&Word>) = words.iter().partition(|w| underscores(w) || leader(w));
    let labels: Vec<Word> = labels.into_iter().cloned().collect();
    // Bounded like the boxes: each leader looks along its line.
    let blanks: Vec<&Word> = blanks.into_iter().take(MAX_DETECTION_BOXES).filter(|w| !leader(w) || !leads_to_a_number(words, w)).collect();
    let lines: Vec<(f64, f64, f64)> = blanks
        .iter()
        .map(|b| (b.rect[0], b.rect[2], b.rect[1]))
        .chain(shapes.rules.iter().take(MAX_DETECTION_BOXES).filter(|r| r[2] - r[0] >= 40.0).map(|r| (r[0], r[2], r[1] + 1.0)))
        .collect();
    for b in blanks {
        let h = (b.rect[3] - b.rect[1]).max(10.0);
        let rect = under_next_line([b.rect[0], b.rect[1], b.rect[2], b.rect[1] + (h * 1.4).clamp(12.0, 22.0)], &lines);
        let l = label_for(&labels, rect);
        push(Kind::Text, rect, l, &mut out);
    }
    // Comb boxes (postcodes, dates, IBANs): one text field per row of cells, found before
    // check boxes so the cells don't each become one.
    for (rect, cells) in combs(boxes) {
        if labels.iter().any(|x| overlaps(x.rect, rect)) {
            continue;
        }
        let l = label_for(&labels, rect);
        push(Kind::Comb { cells }, rect, l, &mut out);
    }
    // Rows and columns of small circles: radio groups. Their labels are then not a check box's.
    let mut used_words = std::collections::HashSet::new();
    let mut radios: Vec<(String, Vec<Candidate>)> = Vec::new();
    for (name, buttons, used) in radio_groups(&labels, &shapes.circles) {
        let mut group = Vec::new();
        for b in buttons {
            push(Kind::Radio { export: b.export }, b.rect, name.clone(), &mut group);
        }
        // With fewer than two free buttons (the rest are fields already) there is no group to add.
        if group.len() >= 2 {
            used_words.extend(used);
            radios.push((name, group));
        }
    }
    // Small squares: check boxes, labelled by the nearer text to their right or left.
    // `existing` contains geometry only: a small square widget of any type reserves its label.
    // Cap examined inputs, not accepted boxes, so duplicates cannot keep this pass running.
    let mut checkboxes: Vec<[f64; 4]> = Vec::new();
    for r in boxes.iter().chain(existing.iter()).take(MAX_DETECTION_BOXES) {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if (5.0..=20.0).contains(&w)
            && (5.0..=20.0).contains(&h)
            && (w / h - 1.0).abs() < 0.25
            && !out.iter().map(|c| &c.rect).chain(checkboxes.iter()).any(|e| overlaps(*e, *r))
        {
            checkboxes.push(*r);
        }
    }
    let checkboxes = sort_reading_order(checkboxes, |r| *r);
    for r in &checkboxes {
        let l = checkbox_label(&labels, *r, &checkboxes, &mut used_words);
        push(Kind::CheckBox, *r, l, &mut out);
    }
    // Empty boxes big enough to write in: text fields inside them.
    for r in boxes {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        let has_text = labels.iter().any(|x| overlaps(x.rect, *r));
        if w >= 40.0 && (12.0..=60.0).contains(&h) && !has_text {
            let inner = [r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0];
            let l = label_for(&labels, *r);
            push(Kind::Text, inner, l, &mut out);
        }
    }
    // Rules: a text field sitting on the line.
    for (n, r) in shapes.rules.iter().enumerate() {
        let w = r[2] - r[0];
        if w < 40.0 {
            continue;
        }
        // A line that underlines text (or a table border with text on it) isn't a blank.
        // Whether text sits on it is judged over the full height, then the field is fitted.
        let rect = [r[0], r[1] + 1.0, r[2], r[1] + 17.0];
        if labels.iter().any(|x| overlaps(x.rect, rect)) {
            continue;
        }
        // Fitting is bounded like the boxes, so a page of countless rules stays cheap.
        let rect = if n < MAX_DETECTION_BOXES { under_next_line(rect, &lines) } else { rect };
        let l = label_for(&labels, rect);
        push(Kind::Text, rect, l, &mut out);
    }
    let mut out = sort_reading_order(out, |c| c.rect);
    // Unique names (Acrobat numbers repeats); unlabelled fields get Text1, Check Box1, …
    // A linear membership scan inside each suffix retry makes a page of unnamed squares
    // cubic even after bounding the geometric passes.
    let mut used: std::collections::HashSet<String> = taken.iter().cloned().collect();
    for c in &mut out {
        let base = match c.kind {
            Kind::Text | Kind::Comb { .. } => "Text",
            Kind::CheckBox => "Check Box",
            Kind::Radio { .. } => "Group",
        };
        c.name = unique_name(&c.name, base, &mut used);
    }
    // One name for all the buttons of a group.
    for (label, mut group) in radios {
        let name = unique_name(&label, "Group", &mut used);
        for c in &mut group {
            c.name.clone_from(&name);
        }
        out.append(&mut group);
    }
    sort_reading_order(out, |c| c.rect)
}

#[cfg(test)]
mod work_bound_tests {
    use super::*;
    use std::cell::Cell;

    // Per-thread so the other detection tests can run concurrently. Count work rather than
    // wall time: appending more hostile rectangles must not add pairwise comparisons.
    thread_local! {
        static COMPARISONS: Cell<usize> = const { Cell::new(0) };
        static INDEX_VISITS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record_comparison() {
        COMPARISONS.set(COMPARISONS.get() + 1);
    }

    pub(super) fn record_index_visit() {
        INDEX_VISITS.set(INDEX_VISITS.get() + 1);
    }

    #[test]
    fn rectangle_budget_bounds_comparisons_before_filtering() {
        for duplicates in [false, true] {
            for existing_only in [false, true] {
                let boxes = (0..MAX_DETECTION_BOXES)
                    .map(|i| {
                        let x = if duplicates { 0.0 } else { i as f64 * 30.0 };
                        [x, 0.0, x + 10.0, 10.0]
                    })
                    .collect();
                let mut shapes = Shapes { boxes, rules: Vec::new(), ..Default::default() };
                let run = |shapes: &Shapes| {
                    if existing_only { detect(&[], &Shapes::default(), &shapes.boxes, &[]) } else { detect(&[], shapes, &[], &[]) }
                };
                COMPARISONS.set(0);
                let expected = run(&shapes);
                let bounded = COMPARISONS.get();
                assert!(bounded > 0 && bounded <= 5 * MAX_DETECTION_BOXES * MAX_DETECTION_BOXES);
                shapes.boxes.extend_from_within(..);
                COMPARISONS.set(0);
                assert_eq!(run(&shapes), expected);
                if existing_only {
                    // Existing widgets are never discarded: doubling them may add tree levels,
                    // but must not restore the full pairwise scan.
                    assert!(COMPARISONS.get() <= bounded + 16 * MAX_DETECTION_BOXES);
                } else {
                    assert_eq!(COMPARISONS.get(), bounded, "discarded inputs add no pairwise work");
                }
            }
        }
    }

    #[test]
    fn many_existing_widgets_do_not_multiply_proposal_work() {
        let mut existing: Vec<_> = (0..100_000)
            .map(|i| {
                let x = i as f64 * 30.0;
                [x, 100.0, x + 10.0, 110.0]
            })
            .collect();
        let shapes = Shapes {
            boxes: (0..MAX_DETECTION_BOXES)
                .map(|i| {
                    let x = i as f64 * 30.0;
                    [x, 0.0, x + 10.0, 10.0]
                })
                .collect(),
            rules: Vec::new(),
            ..Default::default()
        };
        // An exclusion beyond both budgets must still suppress the last drawn candidate.
        let exclusion = [59_970.0, 0.0, 59_980.0, 10.0];
        existing.push(exclusion);
        COMPARISONS.set(0);
        let expected = detect(&[], &shapes, &[exclusion], &[]);
        let baseline_work = COMPARISONS.get();
        COMPARISONS.set(0);
        INDEX_VISITS.set(0);
        let candidates = detect(&[], &shapes, &existing, &[]);
        assert_eq!(candidates.len(), MAX_DETECTION_BOXES - 1);
        assert_eq!(candidates, expected);
        assert!(!candidates.iter().any(|c| c.rect == [59_970.0, 0.0, 59_980.0, 10.0]));
        assert!(COMPARISONS.get() <= baseline_work + 64 * MAX_DETECTION_BOXES, "existing-widget comparisons must not be candidates times widgets");
        assert!(INDEX_VISITS.get() < 100 * MAX_DETECTION_BOXES);
    }

    #[test]
    fn widget_index_matches_linear_overlap_semantics() {
        let mut rects =
            vec![[0.0, 0.0, 10.0, 10.0], [30.0, 20.0, 20.0, 10.0], [f64::NEG_INFINITY, 50.0, f64::INFINITY, 60.0], [f64::NAN, 0.0, 10.0, 10.0]];
        rects.extend((0..500).map(|i| {
            let x = (i % 25) as f64 * 3.0;
            let y = (i / 25) as f64 * 4.0;
            [x, y, x + 2.0, y + 2.0]
        }));
        let index = WidgetIndex::new(&rects).expect("nonempty index");
        for x in -5..40 {
            for y in -5..70 {
                let query = [x as f64, y as f64, x as f64 + 12.0, y as f64 + 12.0];
                let mut remaining = usize::MAX;
                assert_eq!(index.overlaps(query, &mut remaining), rects.iter().any(|r| rectangles_overlap(*r, query)));
            }
        }
    }

    #[test]
    fn adversarial_widget_geometry_exhausts_budget_without_accepting_unchecked_fields() {
        let existing = vec![[1e9, 1e9, -1e9, -1e9]; 100_000];
        let shapes = Shapes {
            boxes: (0..MAX_DETECTION_BOXES)
                .map(|i| {
                    let x = i as f64 * 30.0;
                    [x, 0.0, x + 10.0, 10.0]
                })
                .collect(),
            rules: Vec::new(),
            ..Default::default()
        };
        COMPARISONS.set(0);
        INDEX_VISITS.set(0);
        let candidates = detect(&[], &shapes, &existing, &[]);
        assert!(candidates.is_empty(), "an exhausted search cannot verify any proposal");
        assert!(INDEX_VISITS.get() <= 64 * MAX_DETECTION_BOXES);
        assert!(COMPARISONS.get() < 5 * MAX_DETECTION_BOXES * MAX_DETECTION_BOXES);
    }

    #[test]
    fn repeated_boxes_do_not_change_or_multiply_a_comb() {
        let row = [[10.0, 10.0, 20.0, 22.0], [20.0, 10.0, 30.0, 22.0], [30.0, 10.0, 40.0, 22.0]];
        let mut many = row.to_vec();
        many.extend(std::iter::repeat_n(row[1], 5000));
        assert_eq!(combs(&row), vec![([10.0, 10.0, 40.0, 22.0], 3)]);
        assert_eq!(combs(&many), combs(&row));
    }
}
