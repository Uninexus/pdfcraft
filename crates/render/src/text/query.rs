//! Advanced Search's queries: a phrase, any or all of its words, or a Boolean expression, with
//! the choice of matching other forms of English words and of requiring the words of an "all of
//! the words" search to stand near each other.
//!
//! A [`Query`] is read once and then asked about pages and strings. Each answer is the matches to
//! list and a mask of which of the query's terms were found; the masks of a document's pages,
//! comments and bookmarks are combined, and [`Query::accepts`] says whether the document as a
//! whole satisfies the query. Every term is still matched by the find bar's matcher
//! ([`PageText::find_opts`], [`TextQuery`]), so case, whole words, ligatures and divided words
//! behave as they do there.

use super::search::{self, TextQuery};
use super::{PageText, query_words};
use std::ops::Range;

/// The most terms a query may hold: one bit of the found mask each.
const MAX_TERMS: usize = 64;

/// The deepest a Boolean query may nest, in parentheses and `NOT`s.
const MAX_DEPTH: usize = 32;

/// The longest Boolean query read, in characters.
const MAX_BOOLEAN_CHARS: usize = 4096;

/// The widest "within N words" that can be asked for.
pub const MAX_PROXIMITY: usize = 10_000;

/// How the query's text is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueryMode {
    /// The whole text as one phrase.
    #[default]
    Phrase,
    /// Each word on its own; any one is enough.
    AnyWord,
    /// Each word on its own; the document must hold them all.
    AllWords,
    /// Words and "quoted phrases" joined by `AND`, `OR`, `NOT` and parentheses.
    Boolean,
}

/// The options of one search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueryRules {
    pub mode: QueryMode,
    pub case_sensitive: bool,
    pub whole_words: bool,
    /// A term that is one English word also matches its other forms: plurals, `-ed` and `-ing`.
    pub stemming: bool,
    /// With [`QueryMode::AllWords`]: list only places where every word stands within this many
    /// words of the others, on one page or in one comment or bookmark.
    pub proximity: Option<usize>,
}

/// Why a Boolean query can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// A `"` without its partner.
    OpenQuote,
    /// A parenthesis without its partner.
    Parenthesis,
    /// `AND`, `OR` or `NOT` without something on each side that needs one.
    Operator,
    /// Nothing to look for: an empty query, or only excluded words.
    NothingToFind,
    /// Too many terms, too long or too deeply nested.
    TooComplex,
}

impl QueryError {
    /// The reason in English, for the automation tools; the window words its own.
    pub fn english(self) -> &'static str {
        match self {
            Self::OpenQuote => "the query has a quotation mark without a closing one",
            Self::Parenthesis => "the query's parentheses don't pair up",
            Self::Operator => "AND, OR and NOT each need words to work on",
            Self::NothingToFind => "the query has no word to find (words after NOT are only excluded)",
            Self::TooComplex => "the query is too long, too deeply nested or has more than 64 terms",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Expr {
    Term(usize),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

struct Term {
    text: String,
    literal: TextQuery,
    /// The stem to compare each word with, when stemming applies to this term.
    stem: Option<String>,
    case_sensitive: bool,
    /// Outside every `NOT`, so its matches are listed.
    wanted: bool,
}

impl Term {
    /// With match case, the start of the term that every other form must be written with.
    fn exact_start(&self) -> Option<&str> {
        let length = self.stem.as_ref()?.len().saturating_sub(1).max(1);
        self.case_sensitive.then(|| self.text.get(..length)).flatten()
    }
}

/// The matches in one page or string, and which terms were found there.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hits {
    /// Glyph ranges of a page, or byte ranges of a string; in order and apart.
    pub ranges: Vec<Range<usize>>,
    /// Bit `i` is set when term `i` was found.
    pub found: u64,
}

/// A search query, ready to run.
pub struct Query {
    rules: QueryRules,
    terms: Vec<Term>,
    expr: Expr,
    excludes: bool,
}

impl Query {
    pub fn new(text: &str, rules: QueryRules) -> Result<Self, QueryError> {
        let (words, expr) = match rules.mode {
            QueryMode::Phrase => (vec![(text.to_string(), true)], Expr::Term(0)),
            QueryMode::AnyWord | QueryMode::AllWords => {
                let words: Vec<(String, bool)> = query_words(text).into_iter().map(|w| (w.to_string(), true)).collect();
                let each = (0..words.len()).map(Expr::Term).collect();
                let expr = if rules.mode == QueryMode::AnyWord { Expr::Or(each) } else { Expr::And(each) };
                (words, expr)
            }
            QueryMode::Boolean => Parser::read(text)?,
        };
        if words.is_empty() || words.iter().all(|(word, wanted)| !wanted || word.trim().is_empty()) {
            return Err(QueryError::NothingToFind);
        }
        let excludes = words.iter().any(|(_, wanted)| !wanted);
        let terms = words
            .into_iter()
            .map(|(word, wanted)| Term {
                literal: TextQuery::new(&word, rules.case_sensitive, rules.whole_words),
                stem: (rules.stemming && !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic())).then(|| stem(&word.to_ascii_lowercase())),
                text: word,
                case_sensitive: rules.case_sensitive,
                wanted,
            })
            .collect();
        Ok(Self { rules, terms, expr, excludes })
    }

    /// Whether a document whose pages, comments and bookmarks found `found` satisfies the query.
    pub fn accepts(&self, found: u64) -> bool {
        fn holds(expr: &Expr, found: u64) -> bool {
            match expr {
                Expr::Term(i) => u32::try_from(*i).ok().and_then(|i| found.checked_shr(i)).is_some_and(|bits| bits & 1 == 1),
                Expr::Not(inner) => !holds(inner, found),
                Expr::And(all) => all.iter().all(|e| holds(e, found)),
                Expr::Or(any) => any.iter().any(|e| holds(e, found)),
            }
        }
        holds(&self.expr, found)
    }

    /// Whether the query excludes words, so a document's verdict is known only once all of it has
    /// been read.
    pub fn excludes(&self) -> bool {
        self.excludes
    }

    /// Whether reading more of a document can no longer change that it satisfies the query.
    pub fn settled(&self, found: u64) -> bool {
        !self.excludes && self.accepts(found)
    }

    /// Whether [`QueryRules::proximity`] applies.
    fn near(&self) -> Option<usize> {
        self.rules.proximity.filter(|_| self.rules.mode == QueryMode::AllWords)
    }

    /// The matches on one page, at most `limit`. A limit of 0 still reports the terms found.
    pub fn find_in_page(&self, page: &PageText, limit: usize) -> Hits {
        let near = self.near();
        // Proximity needs every occurrence before any can be listed.
        let each = if near.is_some() { usize::MAX } else { limit.max(1) };
        let found = self.terms.iter().map(|term| {
            let mut ranges = search::find(page, &term.text, self.rules.case_sensitive, self.rules.whole_words, each);
            if let Some(wanted) = &term.stem {
                ranges.extend(page.find_with(|chars| forms_of(chars, wanted, term.exact_start())));
                ranges = search::merge(ranges, each);
            }
            ranges
        });
        let per_term: Vec<Vec<Range<usize>>> = found.collect();
        // The number of the word each glyph stands in, counted once, and only for proximity.
        let mut words = Vec::new();
        if near.is_some() {
            // Words are parted by a gap, a line break or a space glyph the page draws.
            let (mut word, mut parted) = (0usize, false);
            for (i, glyph) in page.glyphs.iter().enumerate() {
                parted |= page.space_before.get(i).copied().unwrap_or(false) || page.line_of.get(i) != page.line_of.get(i.saturating_sub(1));
                if glyph.text.trim().is_empty() {
                    parted = true;
                } else if parted {
                    word += usize::from(!words.is_empty());
                    parted = false;
                }
                words.push(word);
            }
        }
        self.answer(per_term, limit, |glyph| words.get(glyph).copied().unwrap_or(0))
    }

    /// The matches in a string (a comment's thread, a bookmark's title), as byte ranges.
    pub fn find_in_text(&self, text: &str, limit: usize) -> Hits {
        let near = self.near();
        let each = if near.is_some() { usize::MAX } else { limit.max(1) };
        let per_term = self
            .terms
            .iter()
            .map(|term| {
                let mut ranges = term.literal.find_in(text, each);
                if let Some(wanted) = &term.stem {
                    let chars: Vec<char> = text.chars().collect();
                    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).chain(std::iter::once(text.len())).collect();
                    ranges.extend(
                        forms_of(&chars, wanted, term.exact_start()).into_iter().filter_map(|r| Some(*starts.get(r.start)?..*starts.get(r.end)?)),
                    );
                    ranges = search::merge(ranges, each);
                }
                ranges
            })
            .collect();
        // Where each word starts, so the word a byte stands in is found by halving.
        let mut starts = Vec::new();
        let mut in_word = false;
        for (at, c) in text.char_indices() {
            if !c.is_whitespace() && !in_word {
                starts.push(at);
            }
            in_word = !c.is_whitespace();
        }
        self.answer(per_term, limit, |byte| starts.partition_point(|&start| start <= byte))
    }

    fn answer(&self, per_term: Vec<Vec<Range<usize>>>, limit: usize, word_of: impl Fn(usize) -> usize) -> Hits {
        let mut found = 0u64;
        for (i, ranges) in per_term.iter().enumerate().take(MAX_TERMS) {
            if !ranges.is_empty() {
                found |= 1 << i;
            }
        }
        let mut ranges: Vec<Range<usize>> = match self.near() {
            None => per_term.into_iter().zip(&self.terms).filter(|(_, term)| term.wanted).flat_map(|(ranges, _)| ranges).collect(),
            Some(distance) => {
                let near = nearby(&per_term, distance, word_of);
                // The words count only where they stand together.
                if near.is_empty() {
                    found = 0;
                }
                near
            }
        };
        ranges = search::merge(ranges, limit);
        Hits { ranges, found }
    }
}

/// The occurrences that take part in a stretch of at most `distance` words holding every term.
fn nearby(per_term: &[Vec<Range<usize>>], distance: usize, word_of: impl Fn(usize) -> usize) -> Vec<Range<usize>> {
    let mut all: Vec<(usize, usize, Range<usize>)> = per_term
        .iter()
        .enumerate()
        .flat_map(|(term, ranges)| ranges.iter().map(move |r| (term, r.clone())))
        .map(|(term, r)| (word_of(r.start), term, r))
        .collect();
    all.sort_by_key(|(word, _, r)| (*word, r.start));
    let mut count = vec![0usize; per_term.len()];
    let (mut present, mut first, mut listed) = (0usize, 0usize, 0usize);
    let mut out = Vec::new();
    for last in 0..all.len() {
        let Some(&(word, term, _)) = all.get(last) else { break };
        if let Some(n) = count.get_mut(term) {
            present += usize::from(*n == 0);
            *n += 1;
        }
        while let Some(&(start, leaving, _)) = all.get(first) {
            if word.saturating_sub(start) <= distance {
                break;
            }
            if let Some(n) = count.get_mut(leaving) {
                *n = n.saturating_sub(1);
                present -= usize::from(*n == 0);
            }
            first += 1;
        }
        if present == per_term.len() {
            let from = first.max(listed);
            out.extend(all.get(from..=last).unwrap_or_default().iter().map(|(_, _, r)| r.clone()));
            listed = last + 1;
        }
    }
    out
}

/// The character ranges of the words in `chars` whose stem is `wanted`, and which start with
/// `exact` as written when it is given.
fn forms_of(chars: &[char], wanted: &str, exact: Option<&str>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let length = chars.iter().skip(at).take_while(|c| c.is_alphanumeric()).count();
        if length == 0 {
            at += 1;
            continue;
        }
        let word: String = chars.iter().skip(at).take(length).collect();
        let written = exact.is_none_or(|start| word.starts_with(start));
        if written && word.chars().all(|c| c.is_ascii_alphabetic()) && stem(&word.to_ascii_lowercase()) == wanted {
            out.push(at..at + length);
        }
        at += length;
    }
    out
}

/// An English word without its plural, `-ed` or `-ing` ending: the first step of Porter's
/// stemming algorithm (M.F. Porter, "An algorithm for suffix stripping", 1980), with a final `e`
/// and a doubled final consonant evened out so that "bake", "baked" and "baking" agree. Two words
/// match when their stems are the same; a stem need not be a word.
fn stem(word: &str) -> String {
    let mut w: Vec<u8> = word.bytes().collect();
    if w.len() < 3 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return word.to_string();
    }
    // Plurals.
    if w.ends_with(b"sses") || w.ends_with(b"ies") {
        w.truncate(w.len() - 2);
    } else if w.ends_with(b"s") && !w.ends_with(b"ss") && !w.ends_with(b"us") && !w.ends_with(b"is") {
        w.pop();
    }
    // Past and present participles, only where a vowel remains: "red" and "sing" keep theirs.
    for ending in [b"ed".as_slice(), b"ing"] {
        if let Some(left) = w.strip_suffix(ending)
            && (0..left.len()).any(|i| vowel(left, i))
            && left.len() >= 2
            // "need", "speed": not a past tense.
            && !(ending == b"ed" && left.ends_with(b"e"))
        {
            w.truncate(left.len());
            break;
        }
    }
    // "stopp" → "stop", but "fall", "pass" and "buzz" keep both.
    if w.len() > 3 {
        let last = w.len() - 1;
        if w.get(last) == w.get(last - 1) && !vowel(&w, last) && !matches!(w.get(last), Some(b'l' | b's' | b'z')) {
            w.pop();
        }
    }
    if w.len() > 2 && w.ends_with(b"e") {
        w.pop();
    }
    // "study", "studies" and "studied" agree.
    if w.len() > 2
        && w.ends_with(b"y")
        && let Some(last) = w.last_mut()
    {
        *last = b'i';
    }
    String::from_utf8_lossy(&w).into_owned()
}

/// Porter's vowels: a, e, i, o, u, and y after a consonant.
fn vowel(w: &[u8], i: usize) -> bool {
    match w.get(i) {
        Some(b'a' | b'e' | b'i' | b'o' | b'u') => true,
        Some(b'y') => i.checked_sub(1).is_some_and(|before| !vowel(w, before)),
        _ => false,
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Word(String),
}

/// A Boolean query: `OR` binds loosest, then `AND` (also written by putting terms side by side),
/// then `NOT`. The operators are upper case, so "and", "or" and "not" stay words to look for.
struct Parser {
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
    terms: Vec<(String, bool)>,
}

impl Parser {
    fn read(text: &str) -> Result<(Vec<(String, bool)>, Expr), QueryError> {
        if text.chars().count() > MAX_BOOLEAN_CHARS {
            return Err(QueryError::TooComplex);
        }
        let tokens = Self::tokens(text)?;
        if tokens.is_empty() {
            return Err(QueryError::NothingToFind);
        }
        let mut parser = Parser { tokens: tokens.into_iter().peekable(), terms: Vec::new() };
        let expr = parser.or(0, true)?;
        // Only a ")" can be left over.
        if parser.tokens.next().is_some() {
            return Err(QueryError::Parenthesis);
        }
        Ok((parser.terms, expr))
    }

    fn tokens(text: &str) -> Result<Vec<Token>, QueryError> {
        let mut out = Vec::new();
        let mut chars = text.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else if c == '(' || c == ')' {
                chars.next();
                out.push(if c == '(' { Token::Open } else { Token::Close });
            } else if matches!(c, '"' | '\u{201C}' | '\u{201D}') {
                chars.next();
                let mut phrase = String::new();
                loop {
                    match chars.next() {
                        Some('"' | '\u{201C}' | '\u{201D}') => break,
                        Some(c) => phrase.push(c),
                        None => return Err(QueryError::OpenQuote),
                    }
                }
                if !phrase.trim().is_empty() {
                    out.push(Token::Word(phrase));
                }
            } else {
                let mut word = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || matches!(c, '(' | ')' | '"' | '\u{201C}' | '\u{201D}') {
                        break;
                    }
                    word.push(c);
                    chars.next();
                }
                out.push(match word.as_str() {
                    "AND" => Token::And,
                    "OR" => Token::Or,
                    "NOT" => Token::Not,
                    _ => Token::Word(word),
                });
            }
        }
        Ok(out)
    }

    fn or(&mut self, depth: usize, wanted: bool) -> Result<Expr, QueryError> {
        let mut any = vec![self.and(depth, wanted)?];
        while self.tokens.next_if_eq(&Token::Or).is_some() {
            any.push(self.and(depth, wanted)?);
        }
        Ok(if any.len() == 1 { any.remove(0) } else { Expr::Or(any) })
    }

    fn and(&mut self, depth: usize, wanted: bool) -> Result<Expr, QueryError> {
        let mut all = vec![self.not(depth, wanted)?];
        loop {
            if self.tokens.next_if_eq(&Token::And).is_none() && !matches!(self.tokens.peek(), Some(Token::Word(_) | Token::Open | Token::Not)) {
                break;
            }
            all.push(self.not(depth, wanted)?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Expr::And(all) })
    }

    fn not(&mut self, depth: usize, wanted: bool) -> Result<Expr, QueryError> {
        if depth >= MAX_DEPTH {
            return Err(QueryError::TooComplex);
        }
        match self.tokens.next() {
            Some(Token::Not) => Ok(Expr::Not(Box::new(self.not(depth + 1, !wanted)?))),
            Some(Token::Open) => {
                let inner = self.or(depth + 1, wanted)?;
                match self.tokens.next() {
                    Some(Token::Close) => Ok(inner),
                    _ => Err(QueryError::Parenthesis),
                }
            }
            Some(Token::Word(word)) => {
                if self.terms.len() == MAX_TERMS {
                    return Err(QueryError::TooComplex);
                }
                self.terms.push((word, wanted));
                Ok(Expr::Term(self.terms.len() - 1))
            }
            Some(Token::Close) => Err(QueryError::Parenthesis),
            Some(Token::And | Token::Or) | None => Err(QueryError::Operator),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str, mode: QueryMode) -> Query {
        Query::new(text, QueryRules { mode, ..Default::default() }).unwrap()
    }

    fn accepts(q: &Query, document: &str) -> bool {
        q.accepts(q.find_in_text(document, 100).found)
    }

    fn listed<'a>(q: &Query, document: &'a str) -> Vec<&'a str> {
        q.find_in_text(document, 100).ranges.into_iter().map(|r| &document[r]).collect()
    }

    #[test]
    fn boolean_operators_decide_which_documents_match() {
        let q = query("(invoice OR receipt) AND NOT draft", QueryMode::Boolean);
        assert!(accepts(&q, "the receipt"));
        assert!(!accepts(&q, "a draft invoice"));
        assert!(!accepts(&q, "a letter"));
        assert_eq!(listed(&q, "invoice and receipt"), ["invoice", "receipt"]);
        assert_eq!(listed(&q, "a draft invoice"), ["invoice"], "an excluded word is never listed");
        // AND binds tighter than OR; words side by side are ANDed; lower case is a word.
        let q = query("alpha beta OR gamma", QueryMode::Boolean);
        assert!(accepts(&q, "gamma") && accepts(&q, "beta alpha") && !accepts(&q, "alpha"));
        let q = query("\"terms and conditions\" NOT NOT apply", QueryMode::Boolean);
        assert!(accepts(&q, "terms and conditions apply"));
        assert!(!accepts(&q, "terms or conditions apply"));
    }

    #[test]
    fn a_boolean_query_that_cannot_be_read_says_why() {
        let why = |text: &str| Query::new(text, QueryRules { mode: QueryMode::Boolean, ..Default::default() }).err();
        assert_eq!(why("\"open"), Some(QueryError::OpenQuote));
        assert_eq!(why("(a"), Some(QueryError::Parenthesis));
        assert_eq!(why("a)"), Some(QueryError::Parenthesis));
        assert_eq!(why("a AND"), Some(QueryError::Operator));
        assert_eq!(why("OR a"), Some(QueryError::Operator));
        assert_eq!(why("NOT a"), Some(QueryError::NothingToFind));
        assert_eq!(why("  "), Some(QueryError::NothingToFind));
        assert_eq!(why(&"(".repeat(100)), Some(QueryError::TooComplex));
        assert_eq!(why(&"NOT ".repeat(100)), Some(QueryError::TooComplex));
        assert_eq!(why(&"a ".repeat(65)), Some(QueryError::TooComplex));
    }

    #[test]
    fn stemming_finds_the_other_forms_of_a_word() {
        let stemmed = |word: &str, text: &str| {
            let q = Query::new(word, QueryRules { stemming: true, whole_words: true, ..Default::default() }).unwrap();
            listed(&q, text).len()
        };
        for forms in [["bake", "bakes", "baked", "baking"], ["stop", "stops", "stopped", "stopping"], ["study", "studies", "studied", "studying"]] {
            for word in forms {
                assert_eq!(stemmed(word, &forms.join(" ")), 4, "{word}");
            }
        }
        assert_eq!(stemmed("Running", "RUN runs"), 2);
        assert_eq!(stemmed("need", "needs needed needing ne"), 3);
        assert_eq!(stemmed("red", "r reds"), 1);
        assert_eq!(stemmed("sing", "s sings singing"), 2);
        assert_eq!(stemmed("cat", "catalogue concat"), 0);
        // Only single English words are stemmed: a phrase and other scripts are matched as written.
        assert_eq!(stemmed("baked beans", "baking bean"), 0);
        assert_eq!(stemmed("zażółć", "zażółć"), 1);
        // With match case, the other forms keep the term's capitals.
        let q = Query::new("Run", QueryRules { stemming: true, whole_words: true, case_sensitive: true, ..Default::default() }).unwrap();
        assert_eq!(listed(&q, "Run Runs running RUNS"), ["Run", "Runs"]);
    }

    #[test]
    fn proximity_lists_only_words_that_stand_together() {
        let q = Query::new("cat dog", QueryRules { mode: QueryMode::AllWords, proximity: Some(2), ..Default::default() }).unwrap();
        assert!(!accepts(&q, "cat one two three dog"));
        assert_eq!(listed(&q, "cat one two three dog"), Vec::<&str>::new());
        assert_eq!(listed(&q, "cat x dog then far far far away another cat"), ["cat", "dog"]);
        assert_eq!(listed(&q, "dog cat dog"), ["dog", "cat", "dog"]);
    }

    #[test]
    fn a_word_to_exclude_keeps_the_verdict_open_until_all_is_read() {
        let q = query("cat NOT dog", QueryMode::Boolean);
        let found = q.find_in_text("cat", 1).found;
        assert!(q.accepts(found) && !q.settled(found));
        let q = query("cat dog", QueryMode::AllWords);
        assert!(q.settled(q.find_in_text("dog cat", 1).found));
        // A page asked only which words it has lists none of them.
        let hits = q.find_in_text("dog cat", 0);
        assert!(hits.ranges.is_empty() && hits.found == 3);
    }
}
