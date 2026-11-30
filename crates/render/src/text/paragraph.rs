//! Guessing paragraphs from the lines' shapes. A PDF's text carries no paragraphs (a tagged one's structure is not read
//! here), so neighbouring lines in reading order are one paragraph while the second carries on from the first.

use super::PageText;
use super::layout::{along_baseline, compatible, is_rtl};

/// Lines whose glyph heights differ by more than this ratio are of different sizes (a heading and its body).
const SIZE_RATIO: f64 = 1.2;
/// A line pitch, in glyph heights, under which two lines sit side by side rather than one below the other.
const MIN_PITCH: f64 = 0.5;
/// The widest line pitch, in glyph heights, that is line spacing with nothing around it to compare with.
const LOOSE_PITCH: f64 = 2.0;
/// The widest line pitch, in glyph heights, that is line spacing when the lines around repeat it (double spacing).
const MAX_PITCH: f64 = 3.0;
/// A pitch this many times a neighbouring one is extra space between paragraphs.
const EXTRA_SPACE: f64 = 1.3;
/// A pitch within this ratio of a neighbouring one repeats it.
const SAME_PITCH: f64 = 1.15;
/// A line starting this many glyph heights further in than the one above is indented.
const INDENT: f64 = 0.8;
/// The most glyphs a list marker has: "(xviii)" or "[100]".
const MARKER_GLYPHS: usize = 7;

/// A line as its first and last glyph.
type Line = (usize, usize);

/// A line's ink in the frame of a writing direction: `start` to `end` along the text, `across` towards the next line.
struct Shape {
    start: f64,
    end: f64,
    across: f64,
    height: f64,
}

/// The paragraph around glyph `i` as its first and last glyph.
pub(super) fn paragraph_at(text: &PageText, i: usize) -> Option<(usize, usize)> {
    let line = text.line_at(i)?;
    let (mut top, mut bottom) = (line, line);
    while let Some(above) = before(text, top)
        && carries_on(text, above, top)
    {
        top = above;
    }
    while let Some(below) = after(text, bottom)
        && carries_on(text, bottom, below)
    {
        bottom = below;
    }
    Some((top.0, bottom.1.min(text.glyphs.len().saturating_sub(1))))
}

fn before(text: &PageText, (first, _): Line) -> Option<Line> {
    text.line_at(first.checked_sub(1)?)
}

fn after(text: &PageText, (_, last): Line) -> Option<Line> {
    text.line_at(last.checked_add(1)?)
}

/// Whether line `b`, read right after line `a`, belongs to the same paragraph.
fn carries_on(text: &PageText, a: Line, b: Line) -> bool {
    let Some((pitch, upper, lower)) = stacked(text, a, b) else { return false };
    let height = upper.height.min(lower.height);
    let around = [before(text, a).and_then(|above| stacked(text, above, a)), after(text, b).and_then(|below| stacked(text, b, below))];
    let around = || around.iter().flatten().map(|(pitch, _, _)| *pitch);
    if around().any(|other| pitch > other * EXTRA_SPACE) || (pitch > height * LOOSE_PITCH && !around().any(|other| pitch <= other * SAME_PITCH)) {
        return false;
    }
    // A list item starts a paragraph of its own, and its further lines hang indented under it.
    if starts_item(text, b) {
        return false;
    }
    if starts_item(text, a) {
        return true;
    }
    // A first-line indent. Centred lines start further in too, but keep their middle.
    // Measured from the right only when neither line reads left to right; a line of digits goes with its neighbour.
    let sides = [reads_right_to_left(text, a), reads_right_to_left(text, b)];
    let rtl = sides.contains(&Some(true)) && !sides.contains(&Some(false));
    let start = |s: &Shape| if rtl { -s.end } else { s.start };
    let off_centre = ((upper.start + upper.end) - (lower.start + lower.end)).abs() / 2.0;
    !(start(&lower) - start(&upper) > height * INDENT && off_centre > height * MIN_PITCH)
}

/// The pitch from line `a` down to line `b` and their shapes, when `b` could be the next line of `a`'s text: written the
/// same way in a similar size, a line's spacing further on, and overlapping it along the text (not another column).
fn stacked(text: &PageText, a: Line, b: Line) -> Option<(f64, Shape, Shape)> {
    let (u, v) = (direction(text, a)?, direction(text, b)?);
    if !compatible(u, v) {
        return None;
    }
    let (upper, lower) = (shape(text, a, u)?, shape(text, b, u)?);
    let height = upper.height.min(lower.height);
    let pitch = lower.across - upper.across;
    let fits = upper.height.max(lower.height) <= height * SIZE_RATIO
        && pitch > height * MIN_PITCH
        && pitch <= height * MAX_PITCH
        && upper.start.max(lower.start) < upper.end.min(lower.end);
    fits.then_some((pitch, upper, lower))
}

/// The glyphs of a line that show something.
fn ink(text: &PageText, (first, last): Line) -> impl Iterator<Item = &super::TextGlyph> {
    text.glyphs.iter().take(last.saturating_add(1)).skip(first).filter(|g| !g.text.trim().is_empty())
}

/// A line's writing direction: its first visible glyph's. `None` for a blank line.
fn direction(text: &PageText, line: Line) -> Option<[f64; 2]> {
    ink(text, line).next().map(|g| g.direction.map(f64::from))
}

/// The line's shape in the frame where `u` runs along the text, its height and place the means of its glyphs', so a
/// superscript does not move it much. `None` for a blank line, or one with no finite box.
fn shape(text: &PageText, line: Line, u: [f64; 2]) -> Option<Shape> {
    let (mut start, mut end, mut across, mut height, mut count) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0, 0.0);
    for glyph in ink(text, line) {
        let [x0, y0, x1, y1] = along_baseline(&glyph.quad, u);
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            continue;
        }
        (start, end) = (start.min(x0), end.max(x1));
        across += (y0 + y1) / 2.0;
        height += y1 - y0;
        count += 1.0;
    }
    (count > 0.0 && height > 0.0).then(|| Shape { start, end, across: across / count, height: height / count })
}

/// Whether most of the line's letters are of a right-to-left script, so a quoted word does not turn the line round.
/// `None` for a line with no letters.
fn reads_right_to_left(text: &PageText, line: Line) -> Option<bool> {
    let (mut right, mut left) = (0usize, 0usize);
    for c in ink(text, line).flat_map(|g| g.text.chars()).filter(|c| c.is_alphabetic()) {
        if is_rtl(c) {
            right += 1;
        } else {
            left += 1;
        }
    }
    (right + left > 0).then_some(right > left)
}

/// Whether the line's first word is a list marker with text after it: a bullet or dash; a number, letter or roman
/// numeral followed by a full stop or a bracket; or a number in square brackets, as a reference list has.
fn starts_item(text: &PageText, (first, last): Line) -> bool {
    let Some(at) = (first..=last).find(|&k| text.glyphs.get(k).is_some_and(|g| !g.text.trim().is_empty())) else { return false };
    let Some((from, to)) = text.word_at(at) else { return false };
    if to >= last || to.saturating_sub(from) >= MARKER_GLYPHS {
        return false;
    }
    let word: String = text.glyphs.iter().take(to.saturating_add(1)).skip(from).map(|g| g.text.as_str()).collect();
    if matches!(word.as_str(), "•" | "◦" | "▪" | "‣" | "●" | "○" | "■" | "\u{F0B7}" | "-" | "–" | "—" | "*") {
        return true;
    }
    let number = |label: &str| !label.is_empty() && label.len() <= 3 && label.bytes().all(|b| b.is_ascii_digit());
    if let Some(reference) = word.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return number(reference);
    }
    let Some(label) = word.strip_suffix(['.', ')']) else { return false };
    let label = label.strip_prefix('(').unwrap_or(label);
    let lettered = label.len() == 1 && label.bytes().all(|b| b.is_ascii_alphabetic());
    number(label) || lettered || is_roman(label)
}

/// Whether `label` is a roman numeral from 1 to 39 in one case, written in its usual form. Only i, v and x count, so
/// words that happen to be larger numerals ("mix", "did") are left as words.
fn is_roman(label: &str) -> bool {
    let one_case = label.bytes().all(|b| b.is_ascii_lowercase()) || label.bytes().all(|b| b.is_ascii_uppercase());
    let lower = label.to_ascii_lowercase();
    let units = lower.trim_start_matches('x');
    one_case
        && !lower.is_empty()
        && lower.len() - units.len() <= 3
        && matches!(units, "" | "i" | "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix")
}
