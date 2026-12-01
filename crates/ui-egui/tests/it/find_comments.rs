//! The find bar's "Include comments" option: a word only a comment holds is found when the option is on, counted with
//! the page's hits, and moving to it selects the comment; a comment of a hidden type is not found.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support::{self, AppHarness as _};

/// One 300×200 page whose text has no "zebra", with a note whose text has.
const FIXTURE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> /Annots [6 0 R] >> endobj
4 0 obj << /Length 55 >> stream
BT /F1 14 Tf 20 150 Td (The quick brown fox) Tj ET
endstream endobj
5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
6 0 obj << /Type /Annot /Subtype /Text /Rect [20 100 40 120] /NM (note-1) /T (Alice) /Contents (A zebra crossed here) >> endobj
trailer << /Root 1 0 R >>
%%EOF";

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1400.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "zebra.pdf", None, FIXTURE.to_vec()).expect("opens");
            app.set_option(&egui::Context::default(), "left", "closed").unwrap();
            // Opens the find bar with the query, as ⌘F and typing do.
            app.set_option(&egui::Context::default(), "find", "zebra").unwrap();
            app
        }
    });
    h.run_steps(4);
    support::settle(&mut h);
    h.run_steps(3);
    h
}

fn found_nothing(h: &Harness<'static, PdfCraftApp>) -> bool {
    h.query_all_by_label("No matches").count() == 1
}

fn matches_found(h: &Harness<'static, PdfCraftApp>) -> usize {
    h.state().views[0].find.as_ref().map_or(0, |f| f.matches.len())
}

#[test]
fn the_find_bar_finds_a_comment_only_when_asked_to() {
    let mut h = harness();
    assert!(found_nothing(&h), "the page text has no such word");
    assert_eq!(matches_found(&h), 0);

    h.get_by_label("Include comments").click();
    h.run_steps(3);
    assert!(matches_found(&h) > 0, "the comment's text is found");
    assert!(!found_nothing(&h));

    // Next moves to the comment and selects it.
    h.state_mut().views[0].find_step(true);
    h.run_steps(3);
    assert!(!h.state().views[0].session.comments.selection().is_empty(), "the comment is selected");

    // Off again: back to page text only.
    h.get_by_label("Include comments").click();
    h.run_steps(3);
    assert_eq!(matches_found(&h), 0);
}

#[test]
fn a_comment_of_a_hidden_type_is_not_found() {
    let mut h = harness();
    h.get_by_label("Include comments").click();
    h.run_steps(3);
    assert!(matches_found(&h) > 0);

    let id = h.state().views[0].id;
    let hidden = ["Text".to_owned()].into_iter().collect();
    assert!(h.state_mut().session.set_hidden_comment_types(id, hidden), "the type is now hidden");
    h.run_steps(3);
    assert_eq!(matches_found(&h), 0, "a hidden comment is not matched");
}

/// Three pages: "zebra" is in the text of pages 1 and 3, and in a note on page 2 and in a note and its reply on page 3.
const MANY_PAGES: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R 7 0 R 9 0 R] /Count 3 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >> endobj
4 0 obj << /Length 45 >> stream
BT /F1 14 Tf 20 150 Td (A zebra here) Tj ET
endstream endobj
5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
7 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [8 0 R] >> endobj
8 0 obj << /Type /Annot /Subtype /Text /Rect [20 100 40 120] /NM (n2) /T (Alice) /Contents (zebra on page two) >> endobj
9 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 10 0 R /Resources << /Font << /F1 5 0 R >> >> /Annots [11 0 R 12 0 R] >> endobj
10 0 obj << /Length 45 >> stream
BT /F1 14 Tf 20 150 Td (Zebra again) Tj ET
endstream endobj
11 0 obj << /Type /Annot /Subtype /Text /Rect [20 100 40 120] /NM (n3) /T (Alice) /Contents (a zebra note) >> endobj
12 0 obj << /Type /Annot /Subtype /Text /Rect [20 100 40 120] /NM (r3) /T (Bob) /IRT 11 0 R /RT /R /Contents (zebra reply) >> endobj
trailer << /Root 1 0 R >>
%%EOF";

#[test]
fn stepping_through_text_and_comment_hits_stays_on_real_pages_and_survives_a_reopen() {
    use crate::support::AppHarness as _;
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1400.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "many.pdf", None, MANY_PAGES.to_vec()).expect("opens");
            app.set_option(&egui::Context::default(), "left", "closed").unwrap();
            app.set_option(&egui::Context::default(), "find", "zebra").unwrap();
            app
        }
    });
    h.run_steps(4);
    support::settle(&mut h);
    h.run_steps(3);
    let text_only = matches_found(&h);
    assert!(text_only >= 2, "the page text of pages 1 and 3 is found: {text_only}");

    h.get_by_label("Include comments").click();
    h.run_steps(3);
    let with_comments = matches_found(&h);
    assert!(with_comments > text_only, "comments add hits: {text_only} -> {with_comments}");

    let pages = 3;
    let real = |h: &Harness<'static, PdfCraftApp>| {
        let view = &h.state().views[0];
        assert!(view.current() < pages, "the view stays on a real page: {}", view.current());
        let marks = view.find.as_ref().map(|f| f.marks()).unwrap_or_default();
        assert!(marks.len() <= text_only, "only page text is highlighted: {} marks", marks.len());
    };
    for _ in 0..(with_comments * 2 + 2) {
        h.state_mut().views[0].find_step(true);
        h.run_steps(3);
        real(&h);
    }
    for _ in 0..(with_comments * 2 + 2) {
        h.state_mut().views[0].find_step(false);
        h.run_steps(3);
        real(&h);
    }
    assert!(!h.state().views[0].session.comments.selection().is_empty() || with_comments > 0);

    // Closing the bar and opening it again with the option still on lists the same hits.
    h.state_mut().views[0].find = None;
    h.run_steps(3);
    h.set_option("find", "zebra").unwrap();
    h.run_steps(4);
    support::settle(&mut h);
    h.run_steps(3);
    real(&h);
    h.state_mut().views[0].find_step(true);
    h.run_steps(3);
    real(&h);
}

/// What was chosen for one search is there for the next: after closing the bar, in another document, and after the
/// settings are saved and loaded again.
#[test]
fn find_choices_are_kept_for_the_next_search_document_and_run() {
    let mut h = harness();
    h.get_by_label("Include comments").click();
    h.run_steps(3);
    h.state_mut().views[0].find.as_mut().expect("open").options.match_case = true;
    h.run_steps(3);
    let chosen = |h: &Harness<'static, PdfCraftApp>, view: usize| {
        let find = h.state().views[view].find.as_ref().expect("a search");
        (find.include_comments, find.include_bookmarks, find.options.match_case, find.options.whole_word)
    };
    h.state_mut().views[0].find = None;
    h.run_steps(3);
    assert!(h.execute("edit.find"));
    h.run_steps(3);
    assert_eq!(chosen(&h, 0), (true, false, true, false), "reopened");

    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "second.pdf", None, FIXTURE.to_vec()).expect("opens");
    h.run_steps(4);
    assert!(h.execute("edit.find"));
    h.run_steps(3);
    assert_eq!(chosen(&h, 1), (true, false, true, false), "another document");

    let saved = h.state().settings_snapshot();
    let mut again = crate::control::new_app();
    again.apply_settings(&saved);
    again.open_bytes(&egui::Context::default(), "third.pdf", None, FIXTURE.to_vec()).expect("opens");
    let mut next = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        again
    });
    next.run_steps(6);
    assert!(next.execute("edit.find"));
    next.run_steps(3);
    assert_eq!(chosen(&next, 0), (true, false, true, false), "the next run");
}

/// A page without the words, and a note and a bookmark that both hold `text`.
fn note_and_bookmark(text: &str) -> Vec<u8> {
    format!(
        "%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [6 0 R] >> endobj
4 0 obj << /Type /Outlines /First 5 0 R /Last 5 0 R /Count 1 >> endobj
5 0 obj << /Title ({text}) /Parent 4 0 R /Dest [3 0 R /Fit] >> endobj
6 0 obj << /Type /Annot /Subtype /Text /Rect [20 100 40 120] /NM (n1) /T (Alice) /Contents ({text}) >> endobj
trailer << /Root 1 0 R >>
%%EOF"
    )
    .into_bytes()
}

/// A phrase longer than the 1,024 characters the craft-libs matcher takes is searched for in comments and bookmark
/// titles as it is in page text: whole, under match case and whole words, and with `^` as an ordinary character.
#[test]
fn a_long_phrase_is_searched_for_whole_in_comments_and_bookmarks() {
    let held = format!("{}m^2 Zebra Ending", "word ".repeat(360));
    let bytes = note_and_bookmark(&held);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1400.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "long.pdf", None, bytes).expect("opens");
            app.set_option(&egui::Context::default(), "left", "closed").unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("edit.advanced_search"));
    h.run_steps(2);
    {
        let find = h.state_mut().views[0].find.as_mut().expect("searching");
        (find.include_comments, find.include_bookmarks) = (true, true);
    }
    // How many of the note and the bookmark are found for `query` under match case and whole words.
    let mut found = |query: &str, match_case: bool, whole_word: bool| {
        let find = h.state_mut().views[0].find.as_mut().expect("searching");
        find.query = query.to_owned();
        (find.options.match_case, find.options.whole_word) = (match_case, whole_word);
        find.case_query.clear();
        h.run_steps(3);
        support::settle(&mut h);
        h.run_steps(3);
        matches_found(&h)
    };

    // All but the last word's end, so that the query stops inside a word.
    let cut = held.strip_suffix("ing").expect("ends so");
    assert!(cut.chars().count() > 1024);
    assert_eq!(found(&held, false, false), 2, "the whole phrase");
    assert_eq!(found(&held.to_uppercase(), false, false), 2, "case is ignored");
    assert_eq!(found(&held.to_uppercase(), true, false), 0, "unless asked to match it");
    assert_eq!(found(&held, true, true), 2);
    assert_eq!(found(cut, false, false), 2);
    assert_eq!(found(cut, false, true), 0, "not a whole word");
    // The last characters count: the phrase is not shortened.
    assert_eq!(found(&format!("{cut}ed"), false, false), 0);
    assert_eq!(found("m^2", false, false), 2, "a caret stands for itself, as in page text");
}
