//! Web and email links, carried through the page model inside a block's text: the engine marks
//! the linked words and each writer turns the mark into its format's link.
//!
//! The marks are three noncharacters, which no document's real text holds, and the address is
//! written in hexadecimal so that no writer's escaping touches it.

const OPEN: char = '\u{FDD0}';
const MIDDLE: char = '\u{FDD1}';
const CLOSE: char = '\u{FDD2}';

/// Whether `url` is an address an exported file may link to: a web or email address.
pub fn exportable_link(url: &str) -> bool {
    !url.starts_with('#') && craft_wordmodel::link::is_safe_href(url)
}

/// `text` without the mark characters, for text read from a document.
pub fn unmarked(text: &str) -> String {
    text.chars().filter(|c| !matches!(*c, OPEN | MIDDLE | CLOSE)).collect()
}

/// `text` with `part` of it marked as a link to `url`; `None` when `part` isn't in the text
/// outside an earlier link. Spaces are not compared. `at` (0 to 1) says about where along the
/// text the link starts, to choose between repeats of the same words.
pub fn mark_link(text: &str, part: &str, at: f64, url: &str) -> Option<String> {
    let mut inside = false;
    // The text's visible characters outside earlier links, with where each one stands.
    let visible: Vec<(usize, char)> = text
        .char_indices()
        .filter(|(_, c)| {
            inside = (inside || *c == OPEN) && *c != CLOSE;
            !inside && *c != CLOSE && !c.is_whitespace()
        })
        .collect();
    let part: Vec<char> = part.chars().filter(|c| !c.is_whitespace()).collect();
    if part.is_empty() {
        return None;
    }
    let wanted = at * visible.len() as f64;
    let start = visible
        .windows(part.len())
        .enumerate()
        .filter(|(_, w)| w.iter().map(|(_, c)| c).eq(part.iter()))
        .map(|(i, _)| i)
        .min_by(|a, b| (*a as f64 - wanted).abs().total_cmp(&(*b as f64 - wanted).abs()))?;
    let from = visible.get(start)?.0;
    let (last, c) = *visible.get(start + part.len() - 1)?;
    let to = last + c.len_utf8();
    let hex: String = url.bytes().map(|b| format!("{b:02x}")).collect();
    Some(format!("{}{OPEN}{hex}{MIDDLE}{}{CLOSE}{}", text.get(..from)?, text.get(from..to)?, text.get(to..)?))
}

fn address(hex: &str) -> Option<String> {
    let bytes = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok().filter(|u| exportable_link(u))
}

/// `text` cut into its pieces, each with the address it links to.
pub(crate) fn segments(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(OPEN) {
        let Some((hex, after)) = after.split_once(MIDDLE) else { break };
        let Some((linked, after)) = after.split_once(CLOSE) else { break };
        if !before.is_empty() {
            out.push((before.to_string(), None));
        }
        out.push((linked.to_string(), address(hex)));
        rest = after;
    }
    if !rest.is_empty() || out.is_empty() {
        out.push((unmarked(rest), None));
    }
    out
}

/// A writer's finished output with each mark replaced by `tags(address)`, the text before and
/// after a link in that format.
pub(crate) fn resolve(output: String, tags: impl Fn(&str) -> (String, String)) -> String {
    if !output.contains(OPEN) {
        return output;
    }
    let mut out = String::with_capacity(output.len());
    let mut rest = output.as_str();
    while let Some((before, after)) = rest.split_once(OPEN) {
        out.push_str(before);
        let Some((hex, after)) = after.split_once(MIDDLE) else {
            rest = after;
            break;
        };
        let Some((linked, after)) = after.split_once(CLOSE) else {
            rest = after;
            break;
        };
        match address(hex) {
            Some(url) => {
                let (open, close) = tags(&url);
                out.push_str(&open);
                out.push_str(linked);
                out.push_str(&close);
            }
            None => out.push_str(linked),
        }
        rest = after;
    }
    out.push_str(&unmarked(rest));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marked_link_reads_back_and_unsafe_addresses_stay_text() {
        let url = "https://example.com/a_b?x=1&y=*2*";
        let marked = mark_link("See our page or our page today", "our page", 0.6, url).unwrap();
        let pieces = segments(&marked);
        assert_eq!(pieces[0], ("See our page or ".to_string(), None));
        assert_eq!(pieces[1], ("our page".to_string(), Some(url.to_string())));
        assert_eq!(pieces[2], (" today".to_string(), None));
        assert_eq!(resolve(marked.clone(), |u| (format!("[{u}|"), "]".into())), format!("See our page or [{url}|our page] today"));
        // A second link does not nest in the first, and missing words mark nothing.
        assert!(mark_link(&marked, "page today", 0.0, url).is_none());
        assert!(mark_link("abc", "xyz", 0.0, url).is_none());
        let script = mark_link("run this", "this", 0.0, "javascript:alert(1)").unwrap();
        assert_eq!(resolve(script, |u| (u.into(), String::new())), "run this");
        assert!(!exportable_link("javascript:alert(1)") && !exportable_link("#top") && exportable_link("mailto:a@example.com"));
    }
}
