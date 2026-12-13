//! pdfcraft-compare — Compare files: text differences (L4).
//!
//! Both documents' words (in reading order, with page and box) are diffed with Myers'
//! O((N+M)·D) algorithm after the common prefix and suffix are set aside; the edit script is
//! grouped into [`Change`]s — inserted, deleted or replaced runs of words — each with the
//! rectangles to highlight on the old and new pages.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod similarity;

pub use similarity::structural_similarity;

/// A word of one document.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// 0-based page.
    pub page: usize,
    /// [x0, y0, x1, y1] in the page's user space.
    pub rect: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Inserted,
    Deleted,
    Replaced,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Inserted => "Inserted",
            Kind::Deleted => "Deleted",
            Kind::Replaced => "Replaced",
        }
    }
}

/// One side of a change: its words' text, page and rectangles (merged per line).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub text: String,
    /// The page the change is on (for a pure insertion or deletion, where the other side's
    /// words would have been).
    pub page: usize,
    /// The page its last word is on: words changed across a page break are one change.
    pub last_page: usize,
    pub rects: Vec<[f64; 4]>,
    /// For an empty side (the other side's words were inserted or deleted): the box of the
    /// word next to where they would be.
    pub near: Option<[f64; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind,
    pub old: Side,
    pub new: Side,
}

/// What the comparison found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    pub changes: Vec<Change>,
    /// Words in each document.
    pub old_words: usize,
    pub new_words: usize,
}

impl Comparison {
    pub fn count(&self, kind: Kind) -> usize {
        self.changes.iter().filter(|c| c.kind == kind).count()
    }

    /// Whether the documents' text is the same.
    pub fn identical(&self) -> bool {
        self.changes.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Equal,
    Delete,
    Insert,
}

/// Segments longer than this (old + new words) are first split at anchors, so Myers' saved
/// frontiers (O(D²) memory) stay small.
const DIRECT: usize = 3000;

/// The edit script for `a` → `b`.
fn diff(a: &[u64], b: &[u64], out: &mut Vec<Op>, depth: usize) {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    out.extend(std::iter::repeat_n(Op::Equal, prefix));
    let (ma, mb) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    let replace = |out: &mut Vec<Op>| out.extend(std::iter::repeat_n(Op::Delete, ma.len()).chain(std::iter::repeat_n(Op::Insert, mb.len())));
    if ma.len() + mb.len() <= DIRECT {
        out.extend(myers(ma, mb));
    } else {
        let anchors = if depth > 8 { Vec::new() } else { anchors(ma, mb) };
        if anchors.is_empty() {
            // A long stretch with nothing in common: one replacement.
            replace(out);
        } else {
            let (mut i, mut j) = (0, 0);
            for (x, y) in anchors {
                diff(&ma[i..x], &mb[j..y], out, depth + 1);
                out.push(Op::Equal);
                i = x + 1;
                j = y + 1;
            }
            diff(&ma[i..], &mb[j..], out, depth + 1);
        }
    }
    out.extend(std::iter::repeat_n(Op::Equal, suffix));
}

/// Patience anchors: words that occur once in each side, in an order both sides agree on
/// (the longest increasing subsequence of their positions).
fn anchors(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    use std::collections::HashMap;
    let mut count: HashMap<u64, (usize, usize, usize, usize)> = HashMap::new();
    for (i, h) in a.iter().enumerate() {
        let e = count.entry(*h).or_insert((0, 0, 0, 0));
        e.0 += 1;
        e.2 = i;
    }
    for (j, h) in b.iter().enumerate() {
        if let Some(e) = count.get_mut(h) {
            e.1 += 1;
            e.3 = j;
        }
    }
    let mut pairs: Vec<(usize, usize)> = count.values().filter(|e| e.0 == 1 && e.1 == 1).map(|e| (e.2, e.3)).collect();
    pairs.sort();
    // LIS on the b positions (patience sorting with back links).
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; pairs.len()];
    for (k, &(_, y)) in pairs.iter().enumerate() {
        let pos = tails.partition_point(|&t| pairs[t].1 < y);
        if pos > 0 {
            prev[k] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(k);
        } else {
            tails[pos] = k;
        }
    }
    let mut out = Vec::new();
    let mut k = tails.last().copied().unwrap_or(usize::MAX);
    while k != usize::MAX {
        out.push(pairs[k]);
        k = prev[k];
    }
    out.reverse();
    out
}

/// Myers' diff of `a` and `b`: the edit script.
fn myers(a: &[u64], b: &[u64]) -> Vec<Op> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return std::iter::repeat_n(Op::Delete, n).chain(std::iter::repeat_n(Op::Insert, m)).collect();
    }
    let max = n + m;
    let off = max as isize + 1;
    let mut v = vec![0usize; 2 * max + 3];
    // Frontier d only spans diagonals -d..=d: save just that slice.
    let mut trace: Vec<Vec<usize>> = Vec::new();
    let mut found = false;
    'outer: for d in 0..=max as isize {
        trace.push(v[(off - d - 1).max(0) as usize..=(off + d + 1) as usize].to_vec());
        let mut k = -d;
        while k <= d {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = (x as isize - k) as usize;
            while x < n && y < m && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                found = true;
                break 'outer;
            }
            k += 2;
        }
    }
    if !found {
        // Too different: replace everything.
        return std::iter::repeat_n(Op::Delete, n).chain(std::iter::repeat_n(Op::Insert, m)).collect();
    }
    // Walk back through the saved frontiers.
    let mut ops = Vec::new();
    let (mut x, mut y) = (n as isize, m as isize);
    for d in (0..trace.len() as isize).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let base = (off - d - 1).max(0);
        let i = |k: isize| (k + off - base) as usize;
        let prev_k = if k == -d || (k != d && v[i(k - 1)] < v[i(k + 1)]) { k + 1 } else { k - 1 };
        let prev_x = v[i(prev_k)] as isize;
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Equal);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Insert } else { Op::Delete });
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    ops
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Merge word boxes on the same page and line into one rectangle per line.
fn rects(words: &[&Word]) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = Vec::new();
    for w in words {
        let r = w.rect;
        match out.last_mut() {
            Some(l) if (l[1] - r[1]).abs() < (r[3] - r[1]).max(1.0) * 0.5 && r[0] - l[2] < (r[3] - r[1]).max(4.0) * 2.0 && r[0] >= l[0] - 1.0 => {
                l[0] = l[0].min(r[0]);
                l[1] = l[1].min(r[1]);
                l[2] = l[2].max(r[2]);
                l[3] = l[3].max(r[3]);
            }
            _ => out.push(r),
        }
    }
    out
}

fn side(words: &[&Word], neighbour: Option<&Word>) -> Side {
    Side {
        text: words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
        page: words.first().or(neighbour.as_ref()).map_or(0, |w| w.page),
        last_page: words.last().or(neighbour.as_ref()).map_or(0, |w| w.page),
        rects: rects(words),
        near: if words.is_empty() { neighbour.map(|w| w.rect) } else { None },
    }
}

/// Compare two documents' words.
pub fn compare(old: &[Word], new: &[Word]) -> Comparison {
    compare_with(old, new, false)
}

/// [`compare`]; with `ignore_case` two words that differ only in letter case (Unicode lowercase
/// mapping) count as the same word. The words in the result keep their own text.
pub fn compare_with(old: &[Word], new: &[Word], ignore_case: bool) -> Comparison {
    compare_options(old, new, Options { ignore_case, ignore_punctuation: false })
}

/// What [`compare_options`] does not count as a difference between two words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Words that differ only in letter case (Unicode lowercase mapping) are the same word.
    pub ignore_case: bool,
    /// Words that differ only in sentence punctuation ([`is_ignorable_punctuation`]) are the same
    /// word. Words made only of such marks equal one another, never a word with any other character.
    pub ignore_punctuation: bool,
}

/// Whether `c` is punctuation that `ignore_punctuation` removes: full stop, comma, semicolon,
/// colon, exclamation and question marks, quotes, apostrophes, brackets, hyphen and underscore,
/// and the Unicode punctuation for dashes, quotes, bullets and ellipsis (U+2010 to U+2027, U+2038
/// to U+2043, U+2045 to U+2051, U+2053 to U+205E), CJK stops (U+3001 to U+3003) and the Latin-1
/// marks (inverted marks, guillemets, pilcrow, middle dot). Kept, because they change a figure or
/// a name: symbols (`$ + = < > ^ | ~`), `# % & @ * / \`, the section sign, per mille and basis
/// point signs (U+2030 to U+2031), primes (U+2032 to U+2037), the fraction slash (U+2044) and the
/// commercial minus (U+2052). Two further rules, in [`strip_punctuation`], keep a `.` or `,`
/// between two digits and a dash before a digit.
pub fn is_ignorable_punctuation(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}' | '-' | '_')
        || matches!(c, '\u{A1}' | '\u{AB}' | '\u{B6}' | '\u{B7}' | '\u{BB}' | '\u{BF}')
        || matches!(c as u32, 0x2010..=0x2027 | 0x2038..=0x2043 | 0x2045..=0x2051 | 0x2053..=0x205E | 0x3001..=0x3003)
}

/// The word without its ignorable punctuation, or `None` when it has none. A `.` or `,` between
/// two digits stays (10.5 is not 105, 1.000 is not 1,000), and so does a dash directly before a
/// digit unless a letter comes before it (-5 is not 5, but A-5 is A5). A word of only marks gives
/// an empty string.
fn strip_punctuation(text: &str) -> Option<String> {
    if !text.chars().any(is_ignorable_punctuation) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i + 1).copied();
        let digit = |x: Option<char>| x.is_some_and(char::is_numeric);
        let keep = !is_ignorable_punctuation(c)
            || (matches!(c, '.' | ',') && digit(prev) && digit(next))
            || (matches!(c, '-' | '\u{2010}'..='\u{2015}') && digit(next) && !prev.is_some_and(char::is_alphabetic));
        if keep {
            out.push(c);
        }
    }
    Some(out)
}

/// [`compare`] with the differences [`Options`] names left out. The words in the result keep
/// their own text.
pub fn compare_options(old: &[Word], new: &[Word], options: Options) -> Comparison {
    let key = |w: &Word| {
        let mut text = std::borrow::Cow::Borrowed(w.text.as_str());
        // Words of only marks all share one key; a word with any kept character never has it,
        // so they still differ from lettered words.
        if let Some(stripped) = options.ignore_punctuation.then(|| strip_punctuation(&w.text)).flatten() {
            text = std::borrow::Cow::Owned(if stripped.is_empty() { "\u{0}".to_string() } else { stripped });
        }
        if options.ignore_case { hash(&text.to_lowercase()) } else { hash(&text) }
    };
    let a: Vec<u64> = old.iter().map(key).collect();
    let b: Vec<u64> = new.iter().map(key).collect();
    let mut ops = Vec::with_capacity(a.len().max(b.len()));
    diff(&a, &b, &mut ops, 0);

    let mut changes = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut k = 0;
    while k < ops.len() {
        if ops[k] == Op::Equal {
            i += 1;
            j += 1;
            k += 1;
            continue;
        }
        let (mut del, mut ins): (Vec<&Word>, Vec<&Word>) = (Vec::new(), Vec::new());
        while k < ops.len() && ops[k] != Op::Equal {
            match ops[k] {
                Op::Delete => {
                    del.push(&old[i]);
                    i += 1;
                }
                _ => {
                    ins.push(&new[j]);
                    j += 1;
                }
            }
            k += 1;
        }
        let kind = match (del.is_empty(), ins.is_empty()) {
            (false, false) => Kind::Replaced,
            (false, true) => Kind::Deleted,
            _ => Kind::Inserted,
        };
        // Where a one-sided change sits in the other document: next to the neighbouring word.
        let old_near = old.get(i).or_else(|| old.last());
        let new_near = new.get(j).or_else(|| new.last());
        changes.push(Change { kind, old: side(&del, old_near), new: side(&ins, new_near) });
    }
    Comparison { changes, old_words: old.len(), new_words: new.len() }
}

/// The compare report's text: a summary, then each change with its pages.
pub fn report(c: &Comparison, old_name: &str, new_name: &str) -> String {
    report_with_notes(c, old_name, new_name, &[], c.identical())
}

/// [`report`], with `notes` (one line each) after the summary: what a filter hid, what the
/// comparison cannot tell apart.
///
/// `identical` is whether the documents' text is the same, which `c` does not say once a filter
/// has taken changes out of it.
pub fn report_with_notes(c: &Comparison, old_name: &str, new_name: &str, notes: &[String], identical: bool) -> String {
    let mut s = format!(
        "Compare Report\n\nOld file: {old_name}\nNew file: {new_name}\n\n{} {}: {} replaced, {} inserted, {} deleted.\n",
        c.changes.len(),
        if c.changes.len() == 1 { "change" } else { "changes" },
        c.count(Kind::Replaced),
        c.count(Kind::Inserted),
        c.count(Kind::Deleted)
    );
    for note in notes {
        s.push_str(note);
        s.push('\n');
    }
    if identical {
        s.push_str("\nThe documents' text is identical.\n");
    }
    for (n, ch) in c.changes.iter().enumerate() {
        s.push_str(&format!("\n{}. {} (old page {}, new page {})\n", n + 1, ch.kind.label(), ch.old.page + 1, ch.new.page + 1));
        if !ch.old.text.is_empty() {
            s.push_str(&format!("   Old: {}\n", ch.old.text));
        }
        if !ch.new.text.is_empty() {
            s.push_str(&format!("   New: {}\n", ch.new.text));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str, page: usize) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, t)| Word { text: t.into(), page, rect: [10.0 + 40.0 * i as f64, 700.0, 45.0 + 40.0 * i as f64, 710.0] })
            .collect()
    }

    #[test]
    fn identical_text_has_no_changes() {
        let c = compare(&words("the same words here", 0), &words("the same words here", 0));
        assert!(c.identical());
    }

    #[test]
    fn ignoring_case_treats_words_that_differ_only_in_case_as_equal() {
        let (old, new) = (words("Invoice TOTAL due Ärger", 0), words("invoice total DUE ärger now", 0));
        let c = compare(&old, &new);
        assert_eq!((c.changes.len(), c.changes[0].kind), (1, Kind::Replaced));
        let c = compare_with(&old, &new, true);
        let got: Vec<(Kind, &str)> = c.changes.iter().map(|x| (x.kind, x.new.text.as_str())).collect();
        assert_eq!(got, [(Kind::Inserted, "now")]);
        assert!(compare_with(&old, &old, true).identical());
        // A real word change is still a change, and the result keeps each side's own text.
        let c = compare_with(&words("Alpha Beta", 0), &words("alpha GAMMA", 0), true);
        assert_eq!((c.changes.len(), c.changes[0].old.text.as_str(), c.changes[0].new.text.as_str()), (1, "Beta", "GAMMA"));
    }

    #[test]
    fn ignoring_punctuation_treats_words_that_differ_only_in_marks_as_equal() {
        let punct = Options { ignore_punctuation: true, ..Options::default() };
        let (old, new) = (words("Hello, world. (Total) don't \u{201C}quoted\u{201D} end;", 0), words("Hello world Total dont quoted end", 0));
        assert!(!compare(&old, &new).identical(), "marks differ with the option off");
        assert!(compare_options(&old, &new, punct).identical());
        assert!(!compare_options(&old, &new, Options::default()).identical());
        // A figure that changes is still a change: symbols, separators between digits, a sign,
        // per mille, primes, the fraction slash and the section sign are kept.
        for (a, b) in [
            ("$50", "$60"),
            ("$5", "5"),
            ("50%", "50"),
            ("10.5", "105"),
            ("$5.00", "$500"),
            ("1.000", "1,000"),
            ("1,5", "15"),
            ("-5", "5"),
            ("\u{2212}5", "5"),
            ("\u{2013}5", "5"),
            ("50\u{2030}", "50"),
            ("1\u{2044}2", "12"),
            ("5\u{2032}", "5\u{2033}"),
            ("5\u{2032}", "5"),
            ("\u{A7}5", "5"),
            ("1-2", "12"),
        ] {
            let c = compare_options(&words(a, 0), &words(b, 0), punct);
            assert!(!c.identical(), "{a} and {b} must differ");
        }
        // Marks next to figures and letters still go: a trailing stop, a hyphen inside a word.
        for (a, b) in [("5.", "5"), ("10.5,", "10.5"), ("A-5", "A5"), ("well-known", "wellknown"), ("(-5)", "-5"), ("1,000.", "1,000")] {
            let c = compare_options(&words(a, 0), &words(b, 0), punct);
            assert!(c.identical(), "{a} and {b} must be equal");
        }
        // Words of only marks equal each other, but not a missing word or a lettered word.
        assert!(compare_options(&words("a - b", 0), &words("a \u{2014} b", 0), punct).identical());
        assert!(compare_options(&words("a ... b", 0), &words("a \u{2026} b", 0), punct).identical());
        let c = compare_options(&words("a - b", 0), &words("a b", 0), punct);
        assert_eq!((c.changes.len(), c.changes[0].kind), (1, Kind::Deleted));
        assert!(!compare_options(&words("a - b", 0), &words("a x b", 0), punct).identical());
        let c = compare_options(&words("Done. DONE", 0), &words("done", 0), Options { ignore_case: true, ignore_punctuation: true });
        assert_eq!(c.changes.len(), 1);
        assert_eq!(c.changes[0].kind, Kind::Deleted);
    }

    #[test]
    fn insertions_deletions_and_replacements() {
        let old = words("The quick brown fox jumps over the lazy dog", 0);
        let new = words("The quick red fox leaps over the very lazy dog today", 0);
        let c = compare(&old, &new);
        let got: Vec<(Kind, &str, &str)> = c.changes.iter().map(|x| (x.kind, x.old.text.as_str(), x.new.text.as_str())).collect();
        assert_eq!(
            got,
            [(Kind::Replaced, "brown", "red"), (Kind::Replaced, "jumps", "leaps"), (Kind::Inserted, "", "very"), (Kind::Inserted, "", "today"),]
        );
        assert_eq!(c.changes[0].new.rects, [[90.0, 700.0, 125.0, 710.0]]);
        assert_eq!(c.count(Kind::Inserted), 2);
    }

    #[test]
    fn a_change_across_a_page_break_knows_both_pages() {
        let mut old = words("alpha beta", 0);
        old.extend(words("gamma delta", 1));
        let mut new = words("alpha one", 0);
        new.extend(words("two delta", 1));
        let c = compare(&old, &new);
        assert_eq!(c.changes.len(), 1);
        assert_eq!((c.changes[0].new.page, c.changes[0].new.last_page), (0, 1));
    }

    #[test]
    fn deletions_across_pages_keep_their_pages() {
        let mut old = words("alpha beta gamma", 0);
        old.extend(words("delta epsilon", 1));
        let mut new = words("alpha gamma", 0);
        new.extend(words("delta", 1));
        let c = compare(&old, &new);
        let got: Vec<(Kind, usize, &str)> = c.changes.iter().map(|x| (x.kind, x.old.page, x.old.text.as_str())).collect();
        assert_eq!(got, [(Kind::Deleted, 0, "beta"), (Kind::Deleted, 1, "epsilon")]);
        // The deletion's place in the new document: the page of the words around it.
        assert_eq!(c.changes[1].new.page, 1);
        let r = report(&c, "v1.pdf", "v2.pdf");
        assert!(r.contains("2 changes: 0 replaced, 0 inserted, 2 deleted.") && r.contains("Old: epsilon"), "{r}");
    }

    #[test]
    fn adjacent_words_merge_into_one_rectangle_per_line() {
        let old = words("a b c", 0);
        let new = words("x y z", 0);
        let c = compare(&old, &new);
        assert_eq!(c.changes.len(), 1);
        assert_eq!(c.changes[0].new.rects.len(), 1);
    }

    #[test]
    fn long_documents_with_scattered_edits() {
        let text: Vec<String> = (0..20_000).map(|i| format!("w{i}")).collect();
        let old: Vec<Word> = text.iter().map(|t| Word { text: t.clone(), page: 0, rect: [0.0; 4] }).collect();
        let mut new = old.clone();
        for k in [100usize, 5000, 12_000, 19_000] {
            new[k].text = format!("changed{k}");
        }
        new.remove(8000);
        let c = compare(&old, &new);
        assert_eq!(c.changes.len(), 5, "{:?}", c.changes.iter().map(|x| (x.kind, &x.old.text, &x.new.text)).collect::<Vec<_>>());
        assert_eq!(c.count(Kind::Replaced), 4);
    }

    #[test]
    fn very_different_documents_finish() {
        let old: Vec<Word> = (0..30_000).map(|i| Word { text: format!("a{i}"), page: 0, rect: [0.0; 4] }).collect();
        let new: Vec<Word> = (0..30_000).map(|i| Word { text: format!("b{i}"), page: 0, rect: [0.0; 4] }).collect();
        let c = compare(&old, &new);
        assert_eq!(c.changes.len(), 1);
        assert_eq!(c.changes[0].kind, Kind::Replaced);
    }
}

/// Byte offset of pixel (`x`, `y`) in a `w`-wide RGBA buffer, in wide integers so an image past 4 GiB
/// (its `y * w` or `* 4` would wrap a `u32`) still indexes the right pixel; past `usize` it is out of range.
fn rgba_index(x: u32, y: u32, w: u32) -> usize {
    usize::try_from((u128::from(y) * u128::from(w) + u128::from(x)) * 4).unwrap_or(usize::MAX)
}

/// Visual compare: the regions where two renderings of a page differ, as pixel boxes
/// `[x0, y0, x1, y1]` (y down) in `a`'s image. Both images are RGBA; `b` is sampled at the
/// same relative position when sizes differ. Pixels count as different when a channel differs
/// by more than `tolerance`; differing cells of a coarse grid are joined into regions.
pub fn visual_regions(a: (&[u8], u32, u32), b: (&[u8], u32, u32), tolerance: u8) -> Vec<[u32; 4]> {
    let (pa, wa, ha) = a;
    let (pb, wb, hb) = b;
    if wa == 0 || ha == 0 || wb == 0 || hb == 0 {
        return Vec::new();
    }
    // Declared sizes the buffers cannot hold (a damaged render) would overflow the u32 index maths.
    let holds = |px: &[u8], w: u32, h: u32| u128::from(w) * u128::from(h) * 4 <= px.len() as u128;
    if !holds(pa, wa, ha) || !holds(pb, wb, hb) {
        return Vec::new();
    }
    const CELL: u32 = 8;
    let (gw, gh) = (wa.div_ceil(CELL), ha.div_ceil(CELL));
    let mut grid = vec![false; (gw * gh) as usize];
    for y in 0..ha {
        let yb = (y as u64 * hb as u64 / ha as u64) as u32;
        for x in 0..wa {
            let xb = (x as u64 * wb as u64 / wa as u64) as u32;
            let (ia, ib) = (rgba_index(x, y, wa), rgba_index(xb, yb, wb));
            let (Some(ca), Some(cb)) = (pa.get(ia..ia.saturating_add(3)), pb.get(ib..ib.saturating_add(3))) else { continue };
            if ca.iter().zip(cb).any(|(p, q)| p.abs_diff(*q) > tolerance) {
                grid[((y / CELL) * gw + x / CELL) as usize] = true;
            }
        }
    }
    // Connected cells (8-neighbourhood, with a one-cell gap bridged) become one region.
    let mut seen = vec![false; grid.len()];
    let mut out = Vec::new();
    for start in 0..grid.len() {
        if !grid[start] || seen[start] {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(c) = stack.pop() {
            let (cx, cy) = (c as u32 % gw, c as u32 / gw);
            x0 = x0.min(cx);
            y0 = y0.min(cy);
            x1 = x1.max(cx);
            y1 = y1.max(cy);
            for dy in -2i64..=2 {
                for dx in -2i64..=2 {
                    let (nx, ny) = (cx as i64 + dx, cy as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= gw as i64 || ny >= gh as i64 {
                        continue;
                    }
                    let n = (ny as u32 * gw + nx as u32) as usize;
                    if grid[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        out.push([x0 * CELL, y0 * CELL, ((x1 + 1) * CELL).min(wa), ((y1 + 1) * CELL).min(ha)]);
    }
    out
}

#[cfg(test)]
mod visual_tests {
    use super::*;

    fn image(w: u32, h: u32, boxes: &[[u32; 4]]) -> Vec<u8> {
        let mut px = vec![255u8; (w * h * 4) as usize];
        for b in boxes {
            for y in b[1]..b[3] {
                for x in b[0]..b[2] {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
        px
    }

    #[test]
    fn finds_changed_regions() {
        let a = image(200, 200, &[[10, 10, 50, 20]]);
        let b = image(200, 200, &[[10, 10, 50, 20], [120, 150, 160, 170]]);
        assert!(visual_regions((&a, 200, 200), (&a, 200, 200), 16).is_empty());
        let r = visual_regions((&a, 200, 200), (&b, 200, 200), 16);
        assert_eq!(r, [[120, 144, 160, 176]]);
        // Two nearby marks join; distant ones don't.
        let c = image(200, 200, &[[10, 10, 50, 20], [100, 100, 104, 104], [110, 100, 114, 104], [10, 180, 14, 184]]);
        assert_eq!(visual_regions((&a, 200, 200), (&c, 200, 200), 16).len(), 2);
    }
}

#[cfg(test)]
mod visual_hostile_tests {
    use super::*;

    #[test]
    fn absurd_dimensions_with_short_buffers_return_quickly() {
        let px = [0u8; 16];
        let r = visual_regions((&px, u32::MAX, u32::MAX), (&px, 2, 2), 0);
        assert!(r.is_empty());
    }

    #[test]
    fn pixel_offsets_past_four_gib_do_not_wrap() {
        // A 32768 x 32769 RGBA image is 4,295,098,368 bytes, so a buffer that large passes the size check;
        // its last pixel sits past u32::MAX and must not wrap back onto an early pixel.
        let (w, h) = (32768u32, 32769u32);
        let last = rgba_index(w - 1, h - 1, w);
        assert_eq!(last as u64, (u64::from(h - 1) * u64::from(w) + u64::from(w - 1)) * 4);
        assert!(last as u64 > u64::from(u32::MAX));
        assert_eq!(rgba_index(0, 0, w), 0);
        // Out of range for any buffer: saturates instead of overflowing.
        assert_eq!(rgba_index(u32::MAX, u32::MAX, u32::MAX), usize::MAX);
    }
}
