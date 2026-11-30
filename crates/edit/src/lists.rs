//! Bulleted and numbered lists in a text's typed lines: one item to a line, its marker written as
//! ordinary characters before it, so the list is plain text in the file and in any other program.
//! A blank line is not an item; numbering carries on past it.
//!
//! A letter or numeral before a stop also opens many sentences ("v. Smith", "c. 1850"), so lettered
//! and roman markers are read only as a list that counts from "a." or "i." with none left out.

use std::ops::{Range, RangeInclusive};

/// What marks the items of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Bullets,
    Numbers,
    /// "a.", "b." … "z.", then "aa.".
    Letters,
    /// "i.", "ii.", "iii." …
    Roman,
}

/// The bullet written before an item.
const BULLET: char = '•';
/// The marks read as a bullet.
const BULLETS: [char; 8] = [BULLET, '◦', '▪', '‣', '⁃', '*', '-', '–'];
/// The most digits an item's number has: a year opening a sentence ("2026. We began") is text.
const DIGITS: usize = 3;

/// A line's indent, marker with its number, and what follows the marker.
type Parts<'a> = (&'a str, Option<(ListKind, u32)>, &'a str);

/// The item `rest` is once a marker of `kind` has been taken off it. A marker ends at a space or at
/// the end of the line: "-5" and "1.5" are text.
fn item<'a>(indent: &'a str, rest: &'a str, kind: ListKind, number: u32) -> Option<Parts<'a>> {
    let ends = rest.chars().next().is_none_or(char::is_whitespace);
    ends.then(|| (indent, Some((kind, number)), rest.trim_start()))
}

/// The largest letter and roman markers read: "dddd." and "lxxxix.".
const LETTER_MAX: u32 = 26 * 4;
const ROMAN_MAX: u32 = 89;

/// `n` in lower-case roman numerals (for `n` up to [`ROMAN_MAX`]).
fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (value, numeral) in [(50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= value {
            out.push_str(numeral);
            n -= value;
        }
    }
    out
}

/// The highest item a list of `kind` can mark.
fn last_marker(kind: ListKind) -> u32 {
    match kind {
        ListKind::Letters => LETTER_MAX,
        ListKind::Roman => ROMAN_MAX,
        ListKind::Bullets | ListKind::Numbers => u32::MAX,
    }
}

/// The marker of item `number` of a list of `kind`, without the space after it.
fn marker(kind: ListKind, number: u32) -> String {
    match kind {
        ListKind::Bullets => BULLET.to_string(),
        ListKind::Numbers => format!("{number}."),
        ListKind::Letters => {
            let at = number.clamp(1, LETTER_MAX) - 1;
            let letter = char::from(b'a' + u8::try_from(at % 26).unwrap_or(0));
            format!("{}.", letter.to_string().repeat((at / 26) as usize + 1))
        }
        ListKind::Roman => format!("{}.", roman(number.clamp(1, ROMAN_MAX))),
    }
}

/// `line` as an item of a lettered or roman list of `kind`. Lower case only: "A. Smith" and
/// "I. Introduction" are text.
fn read_as(line: &str, kind: ListKind) -> Option<Parts<'_>> {
    let body = line.trim_start();
    let indent = line.get(..line.len() - body.len()).unwrap_or_default();
    let end = body.find(['.', ')']).filter(|end| (1..=8).contains(end))?;
    let word = body.get(..end)?;
    let said = match kind {
        ListKind::Letters => {
            let first = word.chars().next().filter(char::is_ascii_lowercase)?;
            let times = u32::try_from(word.len()).ok().filter(|n| *n <= 4)?;
            word.chars().all(|c| c == first).then(|| (times - 1) * 26 + u32::from(first) - u32::from('a') + 1)?
        }
        ListKind::Roman => (1..=ROMAN_MAX).find(|&n| roman(n) == word)?,
        ListKind::Bullets | ListKind::Numbers => return None,
    };
    item(indent, body.get(end + 1..)?, kind, said)
}

/// The lettered or roman list `lines` make (the ones with nothing on them aside): items of one
/// kind that count from the first of it, with none left out.
fn counted<'a>(lines: impl Iterator<Item = &'a str> + Clone) -> Option<ListKind> {
    [ListKind::Letters, ListKind::Roman].into_iter().find(|&kind| {
        let mut expected = 0;
        let all = lines.clone().filter(|line| !line.trim().is_empty()).all(|line| {
            expected += 1;
            read_as(line, kind).and_then(|(_, marker, _)| marker).is_some_and(|(_, said)| said == expected)
        });
        all && expected > 0
    })
}

/// The kind and number of the lettered or roman item that `text`'s line starting at byte `start`
/// is, when the items above it at its indent count up to it from the first.
fn counted_item(text: &str, start: usize, line: &str) -> Option<(ListKind, u32)> {
    let indent = |line: &str| line.len() - line.trim_start().len();
    [ListKind::Letters, ListKind::Roman].into_iter().find_map(|kind| {
        let (_, marker, _) = read_as(line, kind)?;
        let number = marker?.1;
        let mut expected = number;
        // Blank lines and items indented further are passed over.
        let above = text.get(..start)?.lines().rev().filter(|above| !above.trim().is_empty() && indent(above) <= indent(line));
        for above in above {
            if expected == 1 {
                break;
            }
            let said = read_as(above, kind).filter(|_| indent(above) == indent(line))?.1?.1;
            if said != expected - 1 {
                return None;
            }
            expected = said;
        }
        (expected == 1).then_some((kind, number))
    })
}

/// A line taken apart: its indent, its marker if it has one (with the number a numbered one
/// says), and what follows the marker.
fn parts(line: &str) -> Parts<'_> {
    let body = line.trim_start();
    let indent = line.get(..line.len() - body.len()).unwrap_or_default();
    let bullet = body.strip_prefix(BULLETS).and_then(|rest| item(indent, rest, ListKind::Bullets, 0));
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let number = || {
        let said = body.get(..digits).filter(|_| (1..=DIGITS).contains(&digits))?.parse().ok()?;
        let rest = body.get(digits..)?.strip_prefix(['.', ')'])?;
        item(indent, rest, ListKind::Numbers, said)
    };
    bullet.or_else(number).unwrap_or((indent, None, body))
}

/// The kind of list `text` is: every line with something on it has a marker of that kind.
pub fn list_kind(text: &str) -> Option<ListKind> {
    if let Some(kind) = counted(text.split('\n')) {
        return Some(kind);
    }
    let mut found = None;
    for line in text.split('\n').filter(|line| !line.trim().is_empty()) {
        let (kind, _) = parts(line).1?;
        if found.is_some_and(|other| other != kind) {
            return None;
        }
        found = Some(kind);
    }
    found
}

/// `text` with its lines made a list of `kind`, or with their markers taken off for `None`. A line
/// keeps its indent, and a marker it already has is replaced. Numbers count from the first line's
/// own number, or from 1. A text with nothing on it becomes one empty item.
pub fn set_list(text: &str, kind: Option<ListKind>) -> String {
    set_lines(text, kind, counted(text.split('\n')))
}

/// [`set_list`] on lines of a larger text, `old` saying the lettered or roman list they are in.
fn set_lines(text: &str, kind: Option<ListKind>, old: Option<ListKind>) -> String {
    // Past the last marker of letters or numerals, the list is numbered rather than repeating it.
    let items = u32::try_from(text.split('\n').filter(|line| !line.trim().is_empty()).count()).unwrap_or(u32::MAX);
    let kind = kind.map(|kind| if items > last_marker(kind) { ListKind::Numbers } else { kind });
    let empty = text.trim().is_empty();
    // A lettered or roman list's markers are only taken for markers when the lines are in one.
    let mut number = match text.split('\n').find(|line| !line.trim().is_empty()).and_then(|line| parts(line).1) {
        Some((ListKind::Numbers, first)) if kind == Some(ListKind::Numbers) => first,
        _ => 1,
    };
    let lines: Vec<String> = text
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            if line.trim().is_empty() && !(empty && at == 0) {
                return line.to_string();
            }
            let (indent, _, rest) = old.and_then(|old| read_as(line, old)).unwrap_or_else(|| parts(line));
            match kind {
                None => format!("{indent}{rest}"),
                Some(kind) => {
                    let item = format!("{indent}{} {rest}", marker(kind, number));
                    number = number.saturating_add(1);
                    item
                }
            }
        })
        .collect();
    lines.join("\n")
}

/// The bytes of `text` that its lines `lines` take, without the last one's line break.
fn span(text: &str, lines: &RangeInclusive<usize>) -> Range<usize> {
    let mut at = 0;
    let (mut start, mut end) = (text.len(), text.len());
    for (number, line) in text.split('\n').enumerate() {
        if number == *lines.start() {
            start = at;
        }
        if number == *lines.end() {
            end = at + line.len();
        }
        at += line.len() + 1;
    }
    start.min(end)..end
}

/// A list button: lines `lines` of `text` (all of it for `None`) take `kind`, or lose their markers
/// when they all have it already. Returns the new text and whether the list is now on.
pub fn toggle(text: &str, lines: Option<RangeInclusive<usize>>, kind: ListKind) -> (String, bool) {
    let range = lines.map_or(0..text.len(), |lines| span(text, &lines));
    let part = text.get(range.clone()).unwrap_or_default();
    let old = counted(text.split('\n'));
    let mut lines_of_part = part.split('\n').filter(|line| !line.trim().is_empty()).peekable();
    let all_old = old.filter(|&old| lines_of_part.peek().is_some() && lines_of_part.all(|line| read_as(line, old).is_some()));
    let on = all_old.or_else(|| list_kind(part)) != Some(kind);
    let mut out = text.to_string();
    out.replace_range(range, &set_lines(part, on.then_some(kind), old.or_else(|| counted(part.split('\n')))));
    (out, on)
}

/// Where byte `at` of `before` is in `after`, which differs from it only in the lines' markers: as
/// far from the end of its line as it was.
pub fn moved(before: &str, after: &str, at: usize) -> usize {
    let head = before.get(..at).unwrap_or(before);
    let number = head.matches('\n').count();
    let from_end = before.get(head.len()..).and_then(|tail| tail.split('\n').next()).map_or(0, str::len);
    let mut start = 0;
    for (i, line) in after.split('\n').enumerate() {
        if i == number {
            let mut column = line.len().saturating_sub(from_end);
            while !line.is_char_boundary(column) {
                column -= 1;
            }
            return start + column;
        }
        start += line.len() + 1;
    }
    after.len()
}

/// What Enter does in a list: bytes `range` of the text become `text`, and the caret goes to byte
/// `caret` of the result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enter {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

/// Enter with the caret at byte `at`: in an item, the next item starts (numbered ones after it
/// count on), and on an empty item the list ends. `None` where Enter is only a line break: outside a
/// list, or with the caret before the item's text.
pub fn enter(text: &str, at: usize) -> Option<Enter> {
    let head = text.get(..at)?;
    let start = head.rfind('\n').map_or(0, |i| i + 1);
    let end = text.get(at..)?.find('\n').map_or(text.len(), |i| at + i);
    let line = text.get(start..end)?;
    let mut taken = parts(line);
    if taken.1.is_none() {
        let (kind, _) = counted_item(text, start, line)?;
        taken = read_as(line, kind)?;
    }
    let (indent, its_own, rest) = taken;
    let (kind, number) = its_own?;
    if number >= last_marker(kind) {
        return None;
    }
    if rest.trim().is_empty() {
        return Some(Enter { range: start..end, text: String::new(), caret: start });
    }
    if at < start + (line.len() - rest.len()) {
        return None;
    }
    let mut put = match kind {
        ListKind::Bullets => format!("\n{indent}{} ", line.trim_start().chars().next()?),
        _ => format!("\n{indent}{} ", marker(kind, number.saturating_add(1))),
    };
    let caret = at + put.len();
    put.push_str(text.get(at..end)?.trim_start());
    // The items that counted on from this one move up by one.
    let mut to = end;
    if kind != ListKind::Bullets {
        let mut expected = number.saturating_add(1);
        let mut next = end;
        let mut between = String::new();
        for following in text.get(end..)?.split('\n').skip(1) {
            next += 1 + following.len();
            between.push('\n');
            if following.trim().is_empty() {
                between.push_str(following);
                continue;
            }
            if following.len() - following.trim_start().len() > indent.len() {
                between.push_str(following);
                continue;
            }
            let read = if kind == ListKind::Numbers { Some(parts(following)) } else { read_as(following, kind) };
            let Some((its_indent, its_marker, its_rest)) = read else { break };
            if its_indent != indent || its_marker != Some((kind, expected)) {
                break;
            }
            expected = expected.saturating_add(1);
            put.push_str(&between);
            put.push_str(&format!("{indent}{} {its_rest}", marker(kind, expected)));
            between.clear();
            to = next;
        }
    }
    Some(Enter { range: at..to, text: put, caret })
}

#[cfg(test)]
mod tests {
    use super::{ListKind, enter, list_kind, moved, set_list, toggle};

    /// `text` after Enter where `|` is, with `|` where the caret goes; `None` for a plain break.
    fn pressed(text: &str) -> Option<String> {
        let at = text.find('|')?;
        let mut out = text.replacen('|', "", 1);
        let done = enter(&out, at)?;
        out.replace_range(done.range, &done.text);
        out.insert(done.caret, '|');
        Some(out)
    }

    #[test]
    fn enter_starts_the_next_item_or_ends_the_list() {
        assert_eq!(pressed("• Milk|").as_deref(), Some("• Milk\n• |"));
        assert_eq!(pressed("  - Mi|lk").as_deref(), Some("  - Mi\n  - |lk"));
        assert_eq!(pressed("1. a|\n2. b\n\n3. c\n9. d").as_deref(), Some("1. a\n2. |\n3. b\n\n4. c\n9. d"));
        assert_eq!(pressed("1. a\n2. |").as_deref(), Some("1. a\n|"));
        assert_eq!(pressed("• a\n• |\ntail").as_deref(), Some("• a\n|\ntail"));
        assert_eq!(pressed("plain|"), None);
        assert_eq!(pressed("|• Milk"), None);
    }

    #[test]
    fn a_button_toggles_the_chosen_lines_and_the_caret_stays_with_its_text() {
        let text = "Buy\nMilk\nEggs";
        let (listed, on) = toggle(text, Some(1..=2), ListKind::Numbers);
        assert_eq!((listed.as_str(), on), ("Buy\n1. Milk\n2. Eggs", true));
        assert_eq!(moved(text, &listed, text.len()), listed.len());
        assert_eq!(listed.get(moved(text, &listed, 4)..).and_then(|s| s.get(..4)), Some("Milk"));
        assert_eq!(toggle(&listed, Some(1..=2), ListKind::Numbers), (text.to_string(), false));
        // A caret inside a marker that changes lands on a character.
        let after = set_list("1. a", Some(ListKind::Bullets));
        assert!(after.is_char_boundary(moved("1. a", &after, 1)));
    }

    #[test]
    fn lines_become_a_list_change_kind_and_go_back() {
        let plain = "Milk\n\n  Eggs\nBread";
        let bullets = set_list(plain, Some(ListKind::Bullets));
        assert_eq!(bullets, "• Milk\n\n  • Eggs\n• Bread");
        assert_eq!(list_kind(&bullets), Some(ListKind::Bullets));
        let numbers = set_list(&bullets, Some(ListKind::Numbers));
        assert_eq!(numbers, "1. Milk\n\n  2. Eggs\n3. Bread");
        assert_eq!(list_kind(&numbers), Some(ListKind::Numbers));
        assert_eq!(set_list(&numbers, None), plain);
        assert_eq!(list_kind(plain), None);
        assert_eq!(set_list("", Some(ListKind::Bullets)), "• ");
    }

    /// Lettered and roman lists count on; text that only opens like an item is left as it is.
    #[test]
    fn letters_and_roman_numerals_make_lists() {
        assert_eq!(set_list("a\nb\nc", Some(ListKind::Letters)), "a. a\nb. b\nc. c");
        assert_eq!(set_list("x\ny", Some(ListKind::Roman)), "i. x\nii. y");
        assert_eq!(set_list("a. a\nb. b", Some(ListKind::Roman)), "i. a\nii. b");
        assert_eq!(set_list("a) one\nb) two", None), "one\ntwo");
        assert_eq!(pressed("a. one|\nb. two").as_deref(), Some("a. one\nb. |\nc. two"));
        assert_eq!(pressed("i. a\nii. b\n\niii. c\niv. d\nv. five|").as_deref(), Some("i. a\nii. b\n\niii. c\niv. d\nv. five\nvi. |"));
        assert_eq!(pressed("a. a\nb. b\nc. c\nd. d\ne. e\nf. f\ng. g\nh. h\ni. nine|").map(|s| s.ends_with("\nj. |")), Some(true));
        assert_eq!(list_kind("i. a\nii. b"), Some(ListKind::Roman));
        for text in ["v. Smith ruling", "c. 1850 the mill opened", "pp. 12-15", "A. Smith", "I. Introduction", "b. b\nc. c"] {
            assert_eq!(list_kind(text), None, "{text}");
            assert_eq!(set_list(text, None), text);
            assert_eq!(pressed(&format!("{text}|")), None, "{text}");
        }
        assert_eq!(set_list("Agenda\nv. Smith", Some(ListKind::Numbers)), "1. Agenda\n2. v. Smith");
        // Chosen lines of a counted list are its items, and renumbering passes a sub-item.
        assert_eq!(toggle("a. x\nb. y\nc. z", Some(1..=2), ListKind::Numbers).0, "a. x\n1. y\n2. z");
        assert_eq!(pressed("a. x|\n  i. sub\nb. y").as_deref(), Some("a. x\nb. |\n  i. sub\nc. y"));
    }

    #[test]
    fn numbers_count_from_the_first_and_text_that_only_looks_marked_stays() {
        assert_eq!(set_list("4) four\nfive\n9. six", Some(ListKind::Numbers)), "4. four\n5. five\n6. six");
        for text in ["-5 degrees", "1.5 litres", "2026. We began", "J. Smith", "*note*"] {
            assert_eq!(list_kind(text), None, "{text}");
            assert_eq!(set_list(text, None), text);
        }
        // Mixed markers are no one list.
        assert_eq!(list_kind("- a\n1. b"), None);
        assert_eq!(set_list("- a\n1. b", None), "a\nb");
    }
}
