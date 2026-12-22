//! The tool table: names, descriptions and JSON Schemas for every automation tool.
//!
//! Tool names use `[a-z_]` only (MCP clients reject dots). `command` links a tool to the
//! registry id it automates, so `command_list` can tell an agent which tool runs a menu command.

use serde_json::{Value, json};

use pdfcraft_engine::REDACT_PATTERNS;

use crate::ToolError;

#[derive(Clone, Debug)]
pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// JSON Schema (draft 2020-12 subset) for the arguments object.
    pub input_schema: Value,
    /// Does not change any document or file.
    pub read_only: bool,
    /// May remove content or overwrite files.
    pub destructive: bool,
    /// The registry command this tool automates, if any.
    pub command: Option<&'static str>,
}

fn doc() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "Document id from doc_open or doc_list." })
}

/// A PDF object reference as `[number, generation]`.
fn obj_ref() -> Value {
    json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 2, "maxItems": 2, "description": "[object number, generation]" })
}

fn pages(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 1, "description": format!("1-based page numbers {what}.") })
}

/// The Search & Redact pattern ids, from the engine's registry, so the advertised schema cannot
/// drift from the patterns the runtime accepts.
fn pattern_enum() -> Value {
    json!({ "type": "string", "enum": REDACT_PATTERNS.iter().map(|p| p.id()).collect::<Vec<&str>>() })
}

fn path(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": format!("{what}: 1-based positions from the top level, e.g. [2, 1] = the first child of the second bookmark.") })
}

fn path_arg() -> Value {
    json!({ "type": "string", "description": "A file path (relative to --root when set)." })
}

fn point() -> Value {
    json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] in points from the top-left of the displayed page." })
}

fn measure_points() -> Value {
    json!({"type":"array","items":point(),"minItems":1,"maxItems":2048})
}
fn measure_schema() -> Value {
    schema(
        json!({"doc":doc(),"page":{"type":"integer","minimum":1},"points":measure_points(),"label":{"type":"string","maxLength":512},"author":{"type":"string","maxLength":512}}),
        &["doc", "page", "points"],
    )
}

fn color() -> Value {
    json!({ "type": "string", "description": "#RRGGBB or a name: yellow, red, orange, green, blue, purple, pink, black, gray, white." })
}

/// Properties that pick one comment: its `id` (from comment_list), or `page` + `index`.
fn comment_ref(mut extra: Value) -> Value {
    if let Some(props) = extra.as_object_mut() {
        props.insert("doc".into(), doc());
        props.insert(
            "id".into(),
            json!({ "type": "string", "description": "The comment's id (from comment_list). An id several comments share is refused: pass page and index." }),
        );
        props.insert("page".into(), json!({ "type": "integer", "minimum": 1, "description": "With `index`, instead of `id`." }));
        props.insert(
            "index".into(),
            json!({ "type": "integer", "minimum": 1, "description": "1-based position on the page, as comment_list reports." }),
        );
    }
    extra
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

/// The `language` argument of the recognize tools: one code, or a set joined by `+`.
fn ocr_language() -> Value {
    json!({ "type": "string", "description": "Document language (default en): one code, or up to 8 joined by + (en+fr) to read a page that mixes them. The engine must read every code of a set, or nothing is read; ocr_engines lists each engine's languages." })
}

/// The `engine` argument of the recognize tools: a built-in engine or an add-on's name.
fn ocr_engine() -> Value {
    json!({ "type": "string", "description": "Which engine reads the pages (default ocrs): ocrs, tesseract, auto (ocrs first and tesseract as the second engine, combined by strategy; only the engines that can run take part, and it reads the languages of its first engine), or the name of an OCR add-on (ocr_engines). A named add-on that is missing or cannot run is an error; no other engine reads in its place." })
}

/// The `model` argument of the recognize tools.
fn ocr_model() -> Value {
    json!({ "type": "string", "description": "An OCR add-on to read with, by name (ocr_engines). Only ocrs add-ons run in this build. With engine auto it reads first and the installed tesseract program second; the language codes must be ones the add-on states." })
}

struct T {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    read_only: bool,
    destructive: bool,
    command: Option<&'static str>,
}

const fn t(name: &'static str, title: &'static str, description: &'static str) -> T {
    T { name, title, description, read_only: false, destructive: false, command: None }
}

impl T {
    const fn ro(mut self) -> Self {
        self.read_only = true;
        self
    }
    const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
    const fn cmd(mut self, id: &'static str) -> Self {
        self.command = Some(id);
        self
    }
    fn with(self, input_schema: Value) -> ToolDef {
        ToolDef {
            name: self.name,
            title: self.title,
            description: self.description,
            input_schema,
            read_only: self.read_only,
            destructive: self.destructive,
            command: self.command,
        }
    }
}

/// Every tool, in a stable order.
pub fn tools() -> Vec<ToolDef> {
    // A build with `PDFCRAFT_NO_AI` set registers none of the AI assistant's tools.
    all_tools().into_iter().filter(|t| pdfcraft_engine::AI_ENABLED || !t.name.starts_with("ai_")).collect()
}

fn all_tools() -> Vec<ToolDef> {
    let save_out = json!({ "type": "string", "description": "File to write. Omit to open the result as a new unsaved document instead." });
    let open = json!({ "type": "boolean", "description": "Also open the result as a new document (default: only when out is omitted). A value that is not true or false is refused before out is written. If opening the result then fails, out has already been written and the error is returned." });
    vec![
        t("doc_bates_multi", "Add Bates numbering across files", "Apply one consecutive Bates sequence to an ordered list of PDFs. Each file entry has input and output paths and an optional open or permissions password. The operation first validates every input/output and computes inclusive numeric intervals; dry_run returns that allocation without writing. Existing output files are never replaced. On application, files that cannot be edited or saved are reported individually and later files continue.")
            .destructive()
            .with(schema(json!({
                "files": {"type":"array","minItems":1,"maxItems":1000,"description":"PDFs in Bates sequence order.","items":{"type":"object","properties":{"input":{"type":"string","minLength":1,"description":"Input PDF path."},"output":{"type":"string","minLength":1,"description":"New output PDF path; must not exist."},"password":{"type":"string","description":"Open or permissions password, if needed."}},"required":["input","output"],"additionalProperties":false}},
                "start_number": {"type":"integer","minimum":1,"description":"First number in the sequence (default 1)."}, "digits": {"type":"integer","minimum":1,"maximum":12,"description":"Zero-padded number width (default 6)."},
                "prefix": {"type":"string","maxLength":128,"description":"Bates prefix, up to 128 characters; cannot contain # or >>."}, "suffix": {"type":"string","maxLength":128,"description":"Bates suffix, up to 128 characters; cannot contain # or >>."},
                "dry_run": {"type":"boolean","description":"Return each file's inclusive number interval without writing (default false). Output collisions are checked conservatively: Windows compares case-insensitively, while Unix preserves case, so case-sensitive Windows and case-insensitive Unix volumes can differ from normal runs."}
            }), &["files"])),
        t("doc_batch", "Process files and folders", "Run convert, ocr, optimize and/or pdfa (Save as PDF/A) over files and folders, one file at a time. recursive defaults to false. Preserve paths relative to each selected folder inside out_dir; duplicate inputs run once. Skip unsupported files, links and the output subtree. Existing outputs receive numbered names and are never replaced. Continue after per-file errors unless stop_on_error is true. Return completed/failed/skipped counts and per-file results. Discovery is bounded to 10000 entries and 64 folder levels. Convert must be first and pdfa last; each step can appear once. The pdfa step converts as pdfa_convert does (level 2b by default, or 3b), saves the result and reports its level, bytes_before/bytes_after, warnings, remaining_issues (a count of what verification still finds, e.g. fonts that aren't embedded) and compliant (true when that count is 0). A file with remaining issues is still written and counted completed; run pdfa_verify on the output for the details. A file that cannot be converted (e.g. an encrypted one without the owner's rights) is a per-file error. OCR uses installed models. Optimize uses Reduce File Size settings, optionally overriding target ppi (threshold 1.5 times ppi; black-and-white images go to the larger of ppi and 300) and JPEG quality; a larger candidate keeps the original bytes, and a smaller one that does not reopen with its pages fails the file, publishing nothing for it. Sources and open documents are unchanged.")
            .with(schema(json!({
                "paths": {"type":"array","items":{"type":"string"},"minItems":1,"maxItems":1000},
                "out_dir": {"type":"string"},
                "steps": {"type":"array","items":{"type":"string","enum":["convert","ocr","optimize","pdfa"]},"minItems":1,"maxItems":4,"uniqueItems":true},
                "recursive": {"type":"boolean"}, "stop_on_error": {"type":"boolean"}, "dry_run": {"type":"boolean"},
                "ppi": {"type":"number","minimum":9,"maximum":1600},
                "quality": {"type":"integer","minimum":1,"maximum":100},
                "dpi": {"type":"number","minimum":72,"maximum":600},
                "language": {"type":"string"}, "skip_text_pages": {"type":"boolean"},
                "level": {"type":"string","enum":["2b","3b"],"description":"PDF/A level for the pdfa step (default 2b)."}
            }), &["paths","out_dir","steps"])),
        t("doc_fix_hairlines", "Fix hairlines", "Print production: strokes narrower than narrower_than points on the page (after every transformation; zero-width lines always) are given width points, in page content and form XObjects; Type 3 glyphs and tiling patterns only when asked, changed in place wherever they are used. Both widths at most 10. Returns fixed (strokes), pages, and elsewhere (glyphs and patterns changed that something outside pages also uses); nothing to fix gives 0 and no edit.")
            .cmd("prepress.hairlines")
            .with(schema(
                json!({
                    "doc": doc(), "pages": pages("to fix (default all)"),
                    "narrower_than": { "type": "number", "minimum": 0, "description": "Points on the page (default 0.216)." },
                    "width": { "type": "number", "exclusiveMinimum": 0, "description": "Points on the page (default 0.72)." },
                    "type3": { "type": "boolean" }, "patterns": { "type": "boolean" },
                }),
                &["doc"],
            )),
        t("doc_guides", "List guides", "View, Guides: the ruler guides of a document, each { id, page, axis, position }, in the order they were added; page limits them to one page. Guides are view state kept for as long as the document stays open: never saved into the PDF, never rendered or printed, and not an edit (no undo step, the document is not marked changed). Position is in points on the displayed page (after rotation): a vertical guide's from the left edge, a horizontal guide's from the top edge, to a thousandth of a point. Guides do not follow pages that are inserted, deleted or reordered, nor rotation or cropping, so one may name a page the document no longer has: such guides are still listed and can be removed by id or by that page number.")
            .ro()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1, "description": "Only this 1-based page's guides." } }), &["doc"])),
        t("doc_guide_add", "Add a guide", "View, Guides: add a ruler guide to a page. axis vertical is measured in points from the page's left edge, horizontal from its top edge, on the displayed page (after rotation). It must lie on the page, edges included. A position is rounded to a thousandth of a point (-0 becomes 0), and a guide already at that rounded place is returned with created false instead of being doubled. At most 200 guides per document. View state only (see doc_guides): not saved into the PDF and not undoable; guides are kept by page number and do not follow pages that are inserted, deleted or reordered.")
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1, "description": "1-based page." },
                    "axis": { "type": "string", "enum": ["vertical", "horizontal"] },
                    "position": { "type": "number", "minimum": 0, "description": "Points from the left edge (vertical) or top edge (horizontal) of the displayed page." },
                }),
                &["doc", "page", "axis", "position"],
            )),
        t("doc_guide_move", "Move a guide", "View, Guides: move one guide, by id (from doc_guides), along its axis to position, as dragging it does: a vertical guide to that many points from the page's left edge, a horizontal one from its top edge, on the displayed page (after rotation). Its id, page and axis stay. The position must lie on the page, edges included, and is rounded to a thousandth of a point (-0 becomes 0). Returns the guide with moved: false when it was already at that rounded place. Refused, with nothing changed, for an id no guide has, a guide whose page the document no longer has (the error says so and names doc_guide_remove: there is no page to measure against), a position off the page or not a finite number, and a position where another guide of that page and axis already lies (the error names it): guides are never doubled, so remove one instead. View state only (see doc_guides): not saved into the PDF and not undoable.")
            .with(schema(
                json!({
                    "doc": doc(),
                    "id": { "type": "integer", "minimum": 1, "description": "A guide id from doc_guides." },
                    "position": { "type": "number", "minimum": 0, "description": "Points from the left edge (vertical guide) or top edge (horizontal guide) of the displayed page." },
                }),
                &["doc", "id", "position"],
            )),
        t("doc_guide_remove", "Remove guides", "View, Guides: remove one guide by id (from doc_guides), or clear them: all: true removes every guide of the document, or only those of page when it is given. Give id, or all. Returns how many were removed; an id that is not there removes 0. page need not exist any more. Guides do not follow pages that are inserted, deleted or reordered, nor rotation or cropping, so one may name a page the document no longer has: such guides are still listed and can be removed by id or by that page number. View state only, not undoable.")
            .with(schema(
                json!({
                    "doc": doc(),
                    "id": { "type": "integer", "minimum": 1, "description": "A guide id from doc_guides." },
                    "all": { "type": "boolean", "description": "Remove every guide (of page, when given)." },
                    "page": { "type": "integer", "minimum": 1, "description": "With all: only this 1-based page's guides." },
                }),
                &["doc"],
            )),
        t("doc_guide_snap", "Snap a point to guides", "View, Guides: where a point on a page lands when it snaps to that page's guides (doc_guides). x snaps to the nearest vertical guide and y to the nearest horizontal one, each only when a guide lies within tolerance points (default 4, 0 to 72; 0 snaps only onto a guide); the point is in the guides' own frame, points on the displayed page from its left and top edges. Give x, y, or both. Each answer is { position, guide, snapped }: the guide's position and id when one was in reach, else the position given and a null guide. On a tie the lower position wins. A page with no guides, or one the document no longer has, snaps to nothing. Changes nothing, and it is arithmetic on the listed guides only: it does not move or select anything, and the app does not call it while dragging.")
            .ro()
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1, "description": "The 1-based page whose guides to use." },
                    "x": { "type": "number", "description": "Points from the page's left edge, to snap to a vertical guide." },
                    "y": { "type": "number", "description": "Points from the page's top edge, to snap to a horizontal guide." },
                    "tolerance": { "type": "number", "minimum": 0, "maximum": 72, "description": "How far a guide may be, in points (default 4)." },
                }),
                &["doc", "page"],
            )),
        t("doc_grid_snap", "Snap a point to a grid", "View, Grid: where a point on a page lands when it snaps to a grid of lines you describe. spacing is the distance between main lines in unit (pt, in, mm or cm; default pt), subdivisions (1 to 100) divides it into equal parts, and offset_x and offset_y (same unit) move where a line runs. A call may leave any of the four out when grid_preferences has stored a grid in this session: a left-out one is then the stored one (always in points, so unit does not change it), and the answer's from_preferences lists which came from there, in the order spacing, offset_x, offset_y, subdivisions. With no stored grid, spacing is required (the error says to give it or store a grid with grid_preferences), subdivisions default to 1 and the offsets to 0. A value is converted from unit by multiplying by 72 and dividing by the unit's size last, so a value exactly at a limit converts exactly (5080 mm is exactly 14,400 points). The grid is measured in the guides' frame, from the displayed page's left and top edges (after rotation and /UserUnit). x snaps to the nearest vertical line and y to the nearest horizontal one, never to a line past the page; give x, y, or both, each on the page in points. tolerance (points, 0 to 72) limits how far a line may be; without it the nearest line always wins. On a tie the lower line wins (unlike doc_guide_snap, tolerance has no default). Each answer is { position, snapped }: a line's position is rounded to a thousandth of a point, and a point that did not snap is returned as given; spacing_pt and pitch_pt say the grid in points. Arithmetic only: it changes nothing, and the app has no grid to show or snap to yet.")
            .ro()
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1, "description": "The 1-based page; its size bounds the grid." },
                    "x": { "type": "number", "description": "Points from the page's left edge." },
                    "y": { "type": "number", "description": "Points from the page's top edge." },
                    "spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Distance between main lines, in unit: 0.01 to 14,400 points. Required unless grid_preferences stored a grid." },
                    "unit": { "type": "string", "enum": ["pt", "in", "mm", "cm"], "description": "The unit of spacing and the offsets (default pt)." },
                    "subdivisions": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Equal parts a spacing is divided into (default: the stored grid's, else 1); a line may be no closer than 0.01 point." },
                    "offset_x": { "type": "number", "description": "Where a vertical line runs, from the left edge, in unit (default: the stored grid's, else 0)." },
                    "offset_y": { "type": "number", "description": "Where a horizontal line runs, from the top edge, in unit (default: the stored grid's, else 0)." },
                    "tolerance": { "type": "number", "minimum": 0, "maximum": 72, "description": "How far a line may be, in points (default: any distance)." },
                }),
                &["doc", "page"],
            )),
        t("page_boxes", "List page boxes", "Print production, Set Page Boxes: every page's media, crop, bleed, trim and art boxes as { rect: [x0, y0, x1, y1], set } in PDF user space (points; the origin is the page's bottom-left corner only when the media box starts at 0, 0; not turned by the page's rotate). The rects are the values the viewer uses, not the raw entries: corners put in order, clipped to the media box, and a box the file doesn't set defaults to its parent (crop to media; bleed, trim and art to crop). set is true when the file gives a usable box (a crop or media box inherited from a /Pages node counts); a box is read from the first four entries of its array, which must all be numbers, as the viewer reads them, and any later entry is not read; ignored: true marks a key that is present but unusable (its first four entries are not all numbers, no area, or, for crop, bleed, trim and art, outside the media box), which defaulted instead. rotate is the page's effective /Rotate (inherited, 0 to 359). Where both a bleed and a trim box are set, bleed_past_trim gives the bleed beyond the trim as [left, bottom, right, top] (negative where the bleed stops short). pages limits the listing: ascending order, each page once; at most 2000 pages come back, with total (pages in the document) and truncated. Nothing is changed; page_set_box changes boxes.")
            .ro()
            .with(schema(json!({ "doc": doc(), "pages": pages("to list (default: all)") }), &["doc"])),
        t("doc_inks", "List spot inks", "Print production: the spot colorants (Separation and DeviceN colour spaces) the document uses, each with how many colour spaces name it, and aliasable false for a name that is not UTF-8 (shown as 0x and hex bytes), which no alias can name. Process colorants (Cyan, Magenta, Yellow, Black), All and None are not listed. DeviceN names are read from a total allowance of 2,000,000 entries (a names array shared by many spaces counts once for each); unread_spaces counts the DeviceN spaces left unread when it ran out, whose inks are then missing and counts may be low. Changes nothing.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_ink_aliases", "Alias inks", "Print production, Ink Manager: rename spot colorants so that inks given one name print as one. Each { from, to } pair renames every Separation and DeviceN colorant named from to to, in page and form resources, images, patterns and shadings and the colour spaces kept as their own objects; a space keeps its own alternate space and tint transform, so the page looks the same on screen. A name is looked up once, so a to b with b to c does not become a to c. At most 64 pairs, names of 1 to 127 bytes. Process colorants, All and None are not inks: they are never renamed and cannot be the name an ink is given (None paints nothing, All paints on every plate). A DeviceN space is rewritten whole (names, colorants dictionary, mixing hints) and each colorant of it must stay distinct, so aliases that would merge two inks of one DeviceN space are refused with nothing written; merging inks that are in different spaces is fine. Spaces keep their own alternate and tint transform, so when two inks with different definitions get one name, different_alternates lists the name: the page looks the same on screen but PDF/X wants one definition per name. skipped_nested counts structures nested too deep to be read. Nothing to rename is not an error: renamed is 0 and no edit is made. A document whose DeviceN spaces name more than 2,000,000 colorant entries between them (a names array or dictionary shared by many spaces counts once for each) is refused with nothing written. Undoable.")
            .cmd("print.ink_manager")
            .with(schema(
                json!({
                    "doc": doc(),
                    "aliases": {
                        "type": "array", "minItems": 1, "maxItems": 64,
                        "items": {
                            "type": "object", "additionalProperties": false, "required": ["from", "to"],
                            "properties": { "from": { "type": "string", "minLength": 1, "maxLength": 127 }, "to": { "type": "string", "minLength": 1, "maxLength": 127 } }
                        }
                    }
                }),
                &["doc", "aliases"],
            )),
        t("doc_rename_ink", "Rename ink", "Print production: every Separation and DeviceN colour space naming spot ink from names to instead, with the DeviceN colorant and mixing-hint entries and a page's separation info; each keeps its own alternate and tint transform. to may be a process ink or another spot; renaming onto an ink the file already names prints the two on one plate (merged), and alternates_differ says their alternate spaces differ. A DeviceN naming both is left as it is and counted in refused; if renaming would change an object it uses, the rename fails and nothing changes. Content streams aren't rewritten, so an inline image's own colour space keeps the old name. Process inks, All and None can't be renamed. Names are UTF-8 text, with # and two hex digits for any other byte and for # itself, as in a PDF name; at most 127 bytes once decoded. Returns the document summary with spaces, objects, refused, merged, alternates_differ and complete added; a rename that stopped at a limit or an unreadable object fails with no edit, and no space naming from gives 0 and no edit.")
            .with(schema(
                json!({
                    "doc": doc(),
                    "from": { "type": "string", "minLength": 1, "maxLength": 381, "description": "The spot ink to rename." },
                    "to": { "type": "string", "minLength": 1, "maxLength": 381, "description": "Its new name." },
                }),
                &["doc", "from", "to"],
            )),
        t("attachment_add", "Attach a file", "Attach the file at path to the document (document level, the Attachments panel; not a paper-clip comment on a page). name defaults to the file's name; the attachment's key, unique in the document, is returned. Undoable.")
            .cmd("edit.attach")
            .with(schema(json!({"doc": doc(), "path": {"type": "string"}, "name": {"type": "string"}, "description": {"type": "string"}}), &["doc", "path"])),
        t("dpart_list", "List document parts", "Read-only list of the PDF 2.0 document part tree (/DPartRoot, ISO 32000-2 14.12) in document order, a node before its children (at most 5000 nodes, 64 levels deep; each node is read once, so a cycle ends; only indirect references are followed to nodes): object (the node's object number), parent (the listed node it was reached from; null for the root node), depth, start_page and end_page (1-based, from /Start and /End when they name a page of the document, else null), children (references in /DParts) and metadata (the node's /DPM entries as key and value text, at most 32 entries of 200 characters; nested values read as (array) or (dictionary); the entries of all nodes together are read from one allowance of 4 MiB, each costing its key's length, its raw length when its value is a string or a name, and 32, charged before it is listed and again for every node that lists it, so a /DPM many nodes share is listed against it for each of them; an indirect value is resolved to learn its length, so the one entry that does not fit is read in full once, and then the allowance is spent and no node's /DPM is read) and metadata_truncated (true when the node has /DPM entries that were not listed: past 32, or once the allowance is spent, when every node with a /DPM is flagged, an indirect one without being read, so even if it is empty). `has_root` says whether the catalog has a /DPartRoot dictionary, `record_level` is its /RecordLevel, `skipped` counts references that were not read as nodes and `truncated` says nodes, levels, children or pages past 100,000 (which cannot be turned into page numbers) were left out. An absent /End means the part ends on its start page, so end_page null means /End was not given (or does not name a page). range_inverted is true when both start_page and end_page are given and end_page is smaller than start_page (the part's pages run backwards); inverted_ranges counts those among the listed parts. Both are worked out from the page numbers already read, a part with no end_page is never inverted, and nothing else about the ranges is checked (not overlaps between parts or gaps). range_unresolved is true when /Start or /End is given (anything but a direct null; a reference to a missing or null object counts and is flagged) but start_page or end_page is null for it: the value is not a reference, or the object is not a page the page tree lists (a page past the first 100,000 also reads so, and then `truncated` is true); unresolved_ranges counts those among the listed parts. A part with neither key is not unresolved. parent_mismatch is true for a node other than the root node whose /Parent is not an indirect reference to the node it was reached from (missing, a direct value or null, or another object; the root node, whose /Parent names the /DPartRoot, is never flagged, and a node listed twice is judged against the node given as its parent, the one it is listed under first in document order; references are compared as written, object number and generation with no chain followed, so on a file whose cross-reference table was repaired a child may be flagged though it names the same object under another accepted generation); parent_mismatches counts those among the listed parts. The tree is not otherwise validated and nothing is written; no tool edits document parts. Changes nothing.")
            .ro()
            .with(schema(json!({"doc": doc()}), &["doc"])),
        t("ns_list", "List structure namespaces", "Read-only list of the PDF 2.0 structure namespaces (the /Namespaces array of the /StructTreeRoot, ISO 32000-2 14.7.4.3): object (the dictionary's object number; null when direct), ns (the /NS identifier as short text; null when missing or not a string), has_schema (whether /Schema is present), role_count (entries in /RoleMapNS) and roles (the first 64 entries: type, role = the name it maps to, or the first item of an [name namespace] pair, and role_namespace = the /NS of that pair's namespace when it has one; null for a bare name, which the specification places in the default standard structure namespace). At most 1000 namespaces are read, the same reference listed twice is listed once; `skipped` counts /Namespaces items that are not dictionaries, `truncated` says more were left out, `has_structure_tree` says whether the catalog has a /StructTreeRoot. `duplicate_ns` lists each /NS value that more than one listed namespace carries (a namespace is identified by its /NS, so two dictionaries with the same /NS describe one namespace twice, ISO 32000-2 14.7.4): ns, count and the first 16 object numbers, in order of first appearance; compared as the listed text, which is cut at 200 characters; dictionaries without a string /NS are not compared. Each role also has role_namespace_object (the object number of the pair's second item when it is a reference) and role_namespace_listed (for a pair whose second item is a dictionary: whether the /Namespaces array lists that dictionary, false when it does not or it is direct; null for a bare name, a pair without a dictionary, or, when the list was cut at 1000, a target that was not among the ones read); `unlisted_role_namespaces` counts the false ones among the at most 64 roles listed per namespace, over the namespaces read (not document-wide). `without_ns` counts the namespaces read whose /NS is missing or not a string (their `ns` is null), so they have no identifier to be known by. Nothing else is validated (not that a namespace is used by a structure element, or that role maps are consistent in other ways) and nothing is written; no tool edits namespaces. Changes nothing.")
            .ro()
            .with(schema(json!({"doc": doc()}), &["doc"])),
        t("af_list", "List associated files", "Read-only list of the PDF 2.0 associated files (/AF, ISO 32000-2 14.13) of the document (the catalog) and of every page (at most 2000 rows in all, an /AF array shared by reference is listed once; `truncated` says rows or pages were left out): level, page (1-based, pages only), index (1-based position in that /AF array), relationship (the /AFRelationship as written: Source, Data, Alternative, Supplement, EncryptedPayload, FormData, Schema, Unspecified; null when missing), name (/UF, else /F), description, mime, size (the embedded file's /Params /Size) and embedded (false for a link to an outside file). `without_relationship` counts the listed entries whose /AFRelationship is missing or not a name (ISO 32000-2 requires one on a file specification an /AF array lists), and `not_embedded` those with no embedded file stream (a PDF/A-3 file may not rely on one); both count only the rows listed. Associated files of annotations and other objects are not listed. Changes nothing.")
            .ro()
            .with(schema(json!({"doc": doc()}), &["doc"])),
        t("af_add", "Add an associated file", "Embed the file at path as an attachment and associate it with the document: its file specification (/Type /Filespec with /F, /UF and /EF) gets /AFRelationship and joins the catalog's /AF, so it also appears in the Attachments panel. A file of unknown type is stored as application/octet-stream; `warnings` says so when the document declares PDF/A-1 or PDF/A-2, which restrict embedded files. relationship (required): Source, Data, Alternative, Supplement, FormData, Schema or Unspecified; EncryptedPayload and any other name are refused. At most 256 associated files and 33554432 bytes per file; refused with nothing changed when the catalog's /AF is not an array. name defaults to the file's name (made unique); returns its index in /AF. Needs permission to modify the document. One undo step.")
            .cmd("attachment.associate")
            .with(schema(
                json!({
                    "doc": doc(), "path": {"type": "string"}, "name": {"type": "string"}, "description": {"type": "string"},
                    "relationship": {"type": "string", "enum": ["Source", "Data", "Alternative", "Supplement", "FormData", "Schema", "Unspecified"]},
                }),
                &["doc", "path", "relationship"],
            )),
        t("af_remove", "Remove an associated file", "Remove the document-level associated file at index (1-based, from af_list) from the catalog's /AF, and its attachment too (found by the file specification, not its name) unless keep_attachment is true or another /AF entry, the catalog's or a page's, lists the same file, in which case the attachment stays and the result says so. Needs permission to modify the document. One undo step.")
            .destructive()
            .with(schema(json!({"doc": doc(), "index": {"type": "integer", "minimum": 1}, "keep_attachment": {"type": "boolean"}}), &["doc", "index"])),
        t("af_set_relationship", "Set an associated file's relationship", "Set the /AFRelationship of the document-level associated file at index (1-based, from af_list) to relationship (Source, Data, Alternative, Supplement, FormData, Schema or Unspecified; EncryptedPayload and any other name are refused). ISO 32000-2 14.13 requires one on every file specification an /AF array lists, so this fixes the entries af_list counts in without_relationship, and changes any other. Only the catalog's /AF is changed (page arrays are read, to find who else lists the file). Refused with nothing changed: a catalog with no /AF, an /AF that is not an array or holds more than 256 entries, an index outside it, an entry that is not a file specification dictionary (a number, a string, a stream, or a dictionary whose /Type is not Filespec, or that has none of /F or /UF as a string, /EF as a dictionary and /FS as a name: the catalog, a page, an annotation with its /F flags number, and a file attachment annotation with its /FS dictionary), and a relationship the entry already has. A file specification given by reference that a page's /AF (or another catalog entry) also lists is the same object and changes for them too: `shared_with_other_af` is true then, and errs towards true: it is also true when the page tree cannot be read or has over 100000 pages, though only the first 256 entries of each page's /AF array are looked at, so a listing past them is not seen. A file specification written inside the array itself is changed in a new direct array for the catalog; when the catalog's /AF was an indirect array, the old array object is left as it was, so a page that lists that array keeps the old entry with no relationship (af_list then lists that array for the page, and without_relationship can go up): `array_copied` is true whenever the catalog's /AF was indirect and the specification was written inside it, whether or not a page lists that array. Returns the previous relationship (null when it had none). Needs permission to modify the document. One undo step.")
            .with(schema(
                json!({
                    "doc": doc(), "index": {"type": "integer", "minimum": 1},
                    "relationship": {"type": "string", "enum": ["Source", "Data", "Alternative", "Supplement", "FormData", "Schema", "Unspecified"]},
                }),
                &["doc", "index", "relationship"],
            )),
        t("attachment_delete", "Delete an attachment", "Remove the document-level attachment with this name (as doc_info lists it). Undoable.")
            .destructive()
            .with(schema(json!({"doc": doc(), "name": {"type": "string"}}), &["doc", "name"])),
        t("doc_flatten_transparency", "Flatten transparency", "Print production: each page whose own content paints transparently becomes an opaque picture of that content at dpi pixels per inch (72 to 600, default 300). Its text can no longer be selected or searched, content of hidden layers is dropped and its tags are lost; comments and form fields stay on top as they were. Returns pages_flattened, opaque (pages left alone: nothing transparent) and failed (pages that could not be drawn, left as they were), 1-based. Undoable.")
            .cmd("prepress.flatten_transparency")
            .destructive()
            .with(schema(
                json!({ "doc": doc(), "pages": pages("to flatten (default all)"), "dpi": { "type": "number", "minimum": 72, "maximum": 600 } }),
                &["doc"],
            )),
        t("doc_convert_spots", "Convert spots to process", "Print production: the spot inks named in inks (default every spot ink) become the CMYK their own tint transforms give, across the whole document: colours set in page content, forms, comment and field appearances, images, Indexed lookup tables and axial and radial shadings (the shading's colour is resampled as 64 linear pieces). An ink name uses the PDF name spelling, #20 for a space; the process inks (Cyan, Magenta, Yellow, Black) and All and None are not spot inks. A space is converted only when every ink it names is chosen and its alternate is DeviceCMYK; anything else is left as it is and listed in refused with the reason (an RGB or Lab alternate, a DeviceN that also names an ink not chosen, a picture codec, a type 1 or 4 to 7 shading). The colour-space definitions stay in the file. Returns converted and its parts (paints, images, lookups, shadings, objects), refused, overprint_changed (the objects that paint a converted ink with overprint on: the spot left the process plates alone, the CMYK replaces them where it is nonzero, and where it is zero too under overprint mode 0) and notes (chosen inks no space names). Nothing to convert gives converted 0 and no edit. Undoable.")
            .with(schema(json!({"doc": doc(), "inks": {"type": "array", "items": {"type": "string"}, "description": "spot ink names to convert (default every spot ink)"}}), &["doc"])),
        t("doc_convert_colours", "Convert colours", "Print production: every colour operator in the pages' content and the artwork it draws rewritten in the target space (to: gray, rgb or cmyk) by the standard device formulas (device spaces, ICC by component count, Lab, Indexed, Separation and DeviceN tints; patterns, shadings and inline images stay). Not a prepress separation: no ICC profile and no output intent is used. Spot colours are converted, not kept: exact through a Type 2 tint, otherwise a gray of their darkness; /None stays. preserve_black (default true) keeps pure black as 100% K / gray 0; images (default true) re-encodes 8-bit gray and RGB pictures (JPEG stays JPEG, compressed again at quality 80; CMYK written lossless; soft masks kept), and leaves indexed, CMYK, masked and other pictures as they are; annotations also converts the pages' comment and field appearances. Returns how many colours and pictures changed on how many pages, images_left (pictures not in the target that stayed), and loses_conformance (the PDF/A level and output intents the file declared: it may no longer meet them, and still declares them; standards_remove_id takes that off). Undoable.")
            .cmd("prepress.convert_colors")
            .with(schema(
                json!({
                    "doc": doc(), "pages": pages("to convert (default all)"),
                    "to": { "type": "string", "enum": ["gray", "rgb", "cmyk"] },
                    "preserve_black": { "type": "boolean" }, "images": { "type": "boolean" }, "annotations": { "type": "boolean" },
                }),
                &["doc"],
            )),
        t("attachment_edit", "Edit an attachment description", "Change the description of a document attachment by its exact key from doc_info, or by a unique displayed name. An empty description clears it. The file and other attachment data are preserved. Undoable.")
            .with(schema(json!({"doc": doc(), "key": {"type": "string"}, "name": {"type": "string"}, "description": {"type": "string"}}), &["doc", "description"])),
        t("doc_open", "Open a PDF", "Open a PDF file and return its document id, page count, whether it can be edited, and whether doc_save without a path may write it back (save_in_place, with save_in_place_refused saying why not). A path that ends in open parameters, as help systems pass them (`manual.pdf#page=12`, `#nameddest=Intro` or `#Intro`), opens the file and reports its destination as link_open does; a path that names a file opens as it is. `warnings` lists the errors of the form's scripts on open, including the messages that they were stopped or turned off.")
            .cmd("file.open")
            .with(schema(json!({ "path": { "type": "string" }, "password": { "type": "string", "description": "User or owner password for encrypted files." } }), &["path"])),
        t("doc_list", "List open documents", "List the open documents with their ids, page counts and unsaved state.").ro().with(schema(json!({}), &[])),
        t("doc_info", "Inspect a document", "Metadata, page sizes and labels, page boxes for the pages listed in box_pages (media, crop, bleed, trim, art, normalized and clipped as displayed: `boxes` as points from the top-left of the displayed page, the same rect page_set_box takes; `boxes_user` in PDF user space), bookmarks, annotations, form fields, links, layers and the Layers panel's tree (layer_order), page transitions and display times, the destination it opens at, attachments (each file specification once, with a size counted from the bytes when the file is stored uncompressed, and a declared_size when the size the file declares is not that; and, for a PDF portfolio, the one it presents first), fonts, security, repair notes, warnings (for example when the font list may be incomplete), the objects that could not be read, and whether doc_save without a path may write it back (save_in_place, with save_in_place_refused saying why not).")
            .ro()
            .cmd("file.properties")
            .with(schema(json!({ "doc": doc(), "box_pages": pages("whose page boxes to list (none when omitted, so a long document's reply stays small)") }), &["doc"])),
        t("doc_close", "Close a document", "Close a document. Fails if it has unsaved changes unless discard_changes is true. When it closes, the document's Will Close JavaScript action (catalog /AA /WC) runs first, in the document's script realm; what it changes goes with the document, and its alerts, console lines and errors come back as will_close (left out when it showed nothing). A close that fails runs no action. A runaway chain may take up to 256 actions of up to 10 seconds each.")
            .cmd("file.close")
            .with(schema(json!({ "doc": doc(), "discard_changes": { "type": "boolean" } }), &["doc"])),
        t(
            "doc_save",
            "Save a document",
            "Save to its own file (an incremental update, which keeps signatures valid) or to a new path (a full rewrite, except that a signed document is appended to, so its signatures keep covering the file). The write is atomic. `incremental` in the result says whether the bytes written start with the document's file as it was opened or last saved (the file at `path` is not read again to compare): a file whose damage was repaired on opening is rewritten in full on its first save, except a signed one saved with no changes, which keeps its bytes. flatten_fill_sign bakes Fill & Sign text, marks and signatures into the page first and removes those annotations; other comments and form fields stay. Omit it, or pass false, to leave them editable. If the save then fails, the flatten is taken back, so the document and its unsaved-changes flag are as they were, and so are its undo steps unless the undo stack was full (100 steps: the flatten dropped the oldest, which is not restored); redo steps the flatten cleared are not restored. If a Will Save script changed the document after the flatten, the flatten is kept (undo it to take it back) and the error says so. A failure after the file is written leaves the file with the flatten and the document without it. The document's Will Save JavaScript action (/AA /WS) runs before the bytes are made, so what it changes is saved (reported as will_save), and its Did Save action (/AA /DS) runs once the file is written (reported as did_save, and document shows the state afterwards). A save that fails runs no Did Save action. What Did Save changes is not in the file: the document is left with unsaved changes, so saving again is not guaranteed to leave the same state (the tool is not marked idempotent). Both are left out when they showed nothing. A runaway chain may take up to 256 actions of up to 10 seconds each per event, and a save runs two chains.",
        )
        .destructive()
        .cmd("file.save")
        .with(schema(
            json!({
                "doc": doc(),
                "path": { "type": "string", "description": "Save as this file. Omit to save in place." },
                "full": { "type": "boolean", "description": "Force a full rewrite (or, with false, an incremental update)." },
                "flatten_fill_sign": { "type": "boolean", "description": "Bake Fill & Sign marks into the page before writing. Default false." }
            }),
            &["doc"],
        )),
        t(
            "doc_rename",
            "Rename a document's file",
            "Rename the open document's file on disk, in its own folder; the document stays open with its undo history. The extension is kept (added back when left out). Refused, with the reason, when the document has unsaved changes (save first), has no file yet, the name is taken, the file is in use, or the name can't be a file name on Windows, macOS or Linux (no / \\ : * ? \" < > |, no device names such as CON, no trailing dot, at most 255 bytes, a full path within the system limit).",
        )
        .destructive()
        .with(schema(json!({ "doc": doc(), "name": { "type": "string", "description": "The new file name, with or without the extension." } }), &["doc", "name"])),
        t("doc_set_info", "Set document metadata", "Set a document information entry such as Title, Author, Subject or Keywords, or a custom property under any other name (no spaces, delimiters, / or #; at most 127 bytes; doc_info lists them under custom); an empty value removes it. When the file has XMP metadata, the matching XMP property (dc:title, dc:creator, dc:description, pdf:Keywords, xmp:CreatorTool, pdf:Producer) is changed too, so viewers that read XMP first show the new value, and a custom property is kept there as pdfx:<name> when its name can be an XML name (in a PDF/A file only one already there is changed). Undoable.")
            .with(schema(json!({ "doc": doc(), "key": { "type": "string" }, "value": { "type": "string" } }), &["doc", "key", "value"])),
        t("page_render", "Render a page", "Render one page to a PNG image (default 96 dpi, at most 600). When the picture is incomplete or approximate (content cut at the page's safety budget, a picture left out because its JBIG2 mask is past a decoder limit, a colour painted in a fallback colour), a JSON part follows the image: { page, warnings: [sentence, ...] }.")
            .ro()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "dpi": { "type": "number", "minimum": 1, "maximum": 600 },
                "hide_text_block": { "type": "integer", "minimum": 1, "description": "Render an inline editor background without this paragraph (number from text_paragraphs, resolved as text_edit does: refused once an edit merged that paragraph into a neighbour). Does not modify the document." },
                "hide_added_text": { "type": "integer", "minimum": 1, "description": "Render a retyping background without this added text item (added index from object_list). Mutually exclusive with hide_text_block. Does not modify the document." }
            }), &["doc", "page"])),
        t("model_render", "Render a 3D model", "Draw a page's 3D model (a 3D annotation's PRC stream) to a PNG, framed to fill the image, with headlight shading on a white background. model is its 1-based position among the page's 3D models (default 1). direction is the view direction [x, y, z] from the eye towards the model (default [-1, 1, -1]); Z is up unless the view looks along Z. orbit, in place of direction, frames the model as a viewer's orbit control does (the same size from every side) and applies, in order: view (iso, front, right, top or back; default iso) about up (+x, +y, +z, -x, -y or -z; default +z) with the Front view looking along front (an axis perpendicular to up; default +y, or -z when y is up), then turn [yaw, pitch] in degrees (pitch looks down and stops just short of the up axis), then zoom (a factor, the result held within 0.05 to 50) about the picture point zoom_at [right, up] in picture heights from the centre (default the centre), then pan [right, up] in model radii (it moves the target, so the model moves the other way). perspective defaults to true. U3D models can't be drawn yet and give an error. Does not modify the document.")
            .ro()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "model": { "type": "integer", "minimum": 1 },
                "width": { "type": "integer", "minimum": 1, "maximum": 4096 }, "height": { "type": "integer", "minimum": 1, "maximum": 4096 },
                "direction": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "The view direction from the eye towards the model (default [-1, 1, -1]). Mutually exclusive with orbit." },
                "perspective": { "type": "boolean" },
                "orbit": { "type": "object", "description": "A viewer's orbit moves, applied in the order of these keys; all optional. Mutually exclusive with direction.", "properties": {
                    "view": { "type": "string", "enum": ["iso", "front", "right", "top", "back"], "description": "The view to start from (default iso)." },
                    "up": { "type": "string", "enum": ["+x", "+y", "+z", "-x", "-y", "-z"], "description": "The model axis that appears upward (default +z)." },
                    "front": { "type": "string", "enum": ["+x", "+y", "+z", "-x", "-y", "-z"], "description": "The axis the Front view looks along, perpendicular to up (default +y, or -z when y is up)." },
                    "turn": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[yaw, pitch] in degrees, pitch looking down (default [0, 0])." },
                    "zoom": { "type": "number", "exclusiveMinimum": 0, "description": "A factor on the fitted view (default 1); the result is held within 0.05 to 50." },
                    "zoom_at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "The picture point the zoom keeps still, [right, up] in picture heights from the centre (default [0, 0]). Requires zoom." },
                    "pan": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "Moves the target [right, up] in model radii, so the model moves the other way (default [0, 0]); each held within 1000." }
                }, "additionalProperties": false }
            }), &["doc", "page"])),
        t("object_list", "List editable objects", "List existing paragraphs, Image/Form artwork and added content once, with source kind/index references, displayed rectangles and document generation. Indexes change when content changes; use generation in object_move to reject stale references.")
            .ro().with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1}}), &["doc","page"])),
        t("object_move", "Move objects together", "Atomically translate 1–1000 mixed references from object_list (or with all: true every object on the page) by [dx, dy] in displayed points (right/down). Preserves glyph codes, fonts, image data and relative spacing; success is one undo step. Text used as a clipping path and vertical text are refused. A bad/stale reference refuses the entire move.")
            .with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},
                "objects":{"type":"array","minItems":1,"maxItems":1000,"uniqueItems":true,"items":{
                    "type":"object","properties":{"kind":{"type":"string","enum":["added","text","image"]},"index":{"type":"integer","minimum":1}},"required":["kind","index"],"additionalProperties":false}},
                "all":{"type":"boolean","description":"Every object on the page, instead of objects."},
                "offset":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
                "generation":{"type":"integer","minimum":0,"description":"Use generation returned by object_list to reject a stale selection."}}), &["doc","page","offset"])),
        t("objects_align", "Align or distribute objects", "Align 2 or more (distribute: 3 or more) references from object_list, or with all: true every object on the page, as one undo step. kind left/center/right/top/middle/bottom lines them up on the selection's bounds in displayed page space; distribute_horizontal/distribute_vertical gives equal gaps between them and keeps the outermost two where they are; page_center/page_middle move 1 or more objects as one block to the middle of the page across or down. Returns how many objects moved (0 when they were already in place). Same limits and refusals as object_move; a bad or stale reference changes nothing.")
            .with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},
                "kind":{"type":"string","enum":["left","center","right","top","middle","bottom","distribute_horizontal","distribute_vertical","page_center","page_middle"]},
                "objects":{"type":"array","minItems":1,"maxItems":1000,"uniqueItems":true,"items":{
                    "type":"object","properties":{"kind":{"type":"string","enum":["added","text","image"]},"index":{"type":"integer","minimum":1}},"required":["kind","index"],"additionalProperties":false}},
                "all":{"type":"boolean","description":"Every object on the page, instead of objects."},
                "generation":{"type":"integer","minimum":0,"description":"Use generation returned by object_list to reject a stale selection."}}), &["doc","page","kind"])),
        t("object_copy", "Copy or cut objects together", "Edit ▸ Copy (cut: Cut) of 1–1000 mixed references from object_list, or with all: true every object on the page, as ⌘A then ⌘C select and copy them in Edit a PDF. The copy keeps their content operators and every resource they use (fonts, images, ExtGStates, colour spaces, patterns, shadings) and is kept for object_paste into any open document, also after this one changes or closes. cut then deletes them as one undo step. Refused when the document doesn't allow copying (cut: or changes), or when text used as a clipping path is drawn before them. Returns the count copied and their text.")
            .with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},
                "objects":{"type":"array","minItems":1,"maxItems":1000,"uniqueItems":true,"items":{
                    "type":"object","properties":{"kind":{"type":"string","enum":["added","text","image"]},"index":{"type":"integer","minimum":1}},"required":["kind","index"],"additionalProperties":false}},
                "all":{"type":"boolean","description":"Every object on the page, instead of objects."},
                "cut":{"type":"boolean","description":"Delete them after copying (one undo step)."},
                "generation":{"type":"integer","minimum":0,"description":"Use generation returned by object_list to reject a stale selection."}}), &["doc","page"])),
        t("object_paste", "Paste copied objects", "Edit ▸ Paste of what object_copy copied, onto page of doc as page content that draws the same: where it was, or on the page it came from 18 points down and to the right, and 18 more for each further paste onto the same page; centred when that would leave it off the page. Resources join the page's under names that don't clash; into another document the fonts, images and other objects they use are copied (each once, sharing what is there; refused past 20,000 objects or 256 MB). Pasted content is untagged and in no layer. One undo step.")
            .with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1}}), &["doc","page"])),
        t("text_word_count", "Word count", "Count Unicode words and characters on selected pages (default all), with totals and per-page counts. Table/code exclusions use PDF structure tags, not visual guesses; unclassified text is retained. Image exclusion removes Figure-tagged and invisible/OCR text. Does not run OCR. Copy permission is required. Fails rather than returning a partial total when a page cannot be read.")
            .ro()
            .cmd("file.word_count")
            .with(schema(json!({ "doc": doc(), "pages": pages("to count (default: all)"),
                "exclude_tables": { "type": "boolean" }, "exclude_code": { "type": "boolean" }, "exclude_images": { "type": "boolean" }
            }), &["doc"])),
        t("ai_status", "AI assistant settings", "Show which AI endpoint the assistant would use and whether it is set up. The endpoint is any OpenAI-compatible chat server: a local model server (for example Ollama at http://localhost:11434/v1 or LM Studio at http://localhost:1234/v1) or a hosted API with an API key. Settings come from these arguments, then config_file (JSON with base_url, api_key, model), then the PDFCRAFT_AI_BASE_URL, PDFCRAFT_AI_MODEL and PDFCRAFT_AI_API_KEY environment variables. The key is never returned, only whether one is set. With test true the server's model list is requested to check that it can be reached. With provider chatgpt the answer comes from the ChatGPT plan signed in to in Preferences (chatgpt_session is that chatgpt.json; PDFCRAFT_AI_PROVIDER and PDFCRAFT_AI_CHATGPT_SESSION work too). Off by default: nothing is sent anywhere until ai_ask, ai_summarize, ai_translate or ai_redaction_suggest is called with an endpoint configured.")
            .ro()
            .with(schema(json!({ "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 }, "test": { "type": "boolean", "description": "Contact the server (GET /models) to check the address and key." } }), &[])),
        t("ai_ask", "Ask the AI assistant about a document", "Ask a question about the text of a document (all pages by default, at most 200, cut to about 60,000 characters) and return the model's answer. The page text is sent to the configured OpenAI-compatible endpoint (see ai_status) and to nowhere else; use a local model server to keep it on this machine. Needs permission to copy text. Pages without text (scans before OCR) give the model nothing to read. Changes nothing in the document.")
            .ro()
            .with(schema(json!({ "doc": doc(), "question": { "type": "string", "minLength": 1 }, "pages": pages("to send (default: all)"),
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc", "question"])),
        t("ai_summarize", "Summarize a document with the AI assistant", "Ask the configured AI model (see ai_status) for a short summary with key points and page numbers. Same page selection, size limits, privacy and permission rules as ai_ask: the page text goes only to your configured endpoint. Changes nothing in the document.")
            .ro()
            .with(schema(json!({ "doc": doc(), "pages": pages("to summarize (default: all)"),
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc"])),
        t("ai_translate", "Translate a document with the AI assistant", "Ask the configured AI model (see ai_status) to translate the text of the pages into language (a name such as Spanish or French (Canada)). Same page selection, size limits, privacy and permission rules as ai_ask. Returns the translated text; the document is not changed.")
            .ro()
            .with(schema(json!({ "doc": doc(), "language": { "type": "string", "minLength": 1, "maxLength": 60 }, "pages": pages("to translate (default: all)"),
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc", "language"])),
        t("ai_redaction_suggest", "Suggest passages to redact with the AI assistant", "Ask the configured AI model (see ai_status) which passages of the pages look personal or confidential (names, addresses, email addresses, phone, identity, account, card and tax numbers). Only passages that really occur in the text the model was given are returned (whitespace folded, matched case-sensitively, whereas redact_mark words match ignoring case), each with its pages and how many times it occurs; not_in_text counts what the model named that is not in that text (not returned). The text is cut to about 60,000 characters: pages_sent lists the pages the model really received and truncated says whether some text was left out. At most 200 passages are read from the reply. A model can miss things or flag too much, so this is a starting list, not a check. Same page selection, size limits, privacy and permission rules as ai_ask: the page text goes only to your configured endpoint. Changes nothing and marks nothing: review the list, then give the ones you accept to redact_mark as words.")
            .ro()
            .with(schema(json!({ "doc": doc(), "pages": pages("to send (default: all)"),
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc"])),
        t("ai_alt_text_suggest", "Suggest alternate text for figures with the AI assistant", "Ask the configured AI model (see ai_status) for alternate text for the tagged figures that have none (from accessibility_figures; at most 100 per call, only those that sit on a page), or for the ones named in `figures` (at most 100 figure numbers from accessibility_figures, which may already have text; more than 100, a number that is not a figure, or a figure drawn on no page is refused before anything is sent). The model is given the text of the pages those figures are on, never the pictures, so a suggestion rests on captions and nearby words only and a figure the text says nothing about is left out: check each one against the figure. Returns suggestions (figure, page, alt: one line, at most 250 characters), asked (the figures it was asked about), unanswered (asked and heard but not described, or described with an unusable text), ignored (reply entries that name no figure it was asked about and sent, or repeat one), not_sent (figures whose page the size limit of about 60,000 characters left out; they are not described), pages_sent and truncated. Only the first 200 entries of a reply are read. With no figure to describe, nothing is sent and the model is not contacted. Same size limits, privacy and permission rules as ai_ask: the page text goes only to your configured endpoint. Changes nothing: review the list, then set the ones you accept with accessibility_set_alts (one undo step) or accessibility_set_alt. A model can be wrong; this is a starting point, not a check.")
            .ro()
            .with(schema(json!({ "doc": doc(), "figures": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 1, "description": "Figure numbers to describe (default: every figure without alternate text)." },
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc"])),
        t("ai_edit_plan", "Plan document edits with the AI assistant", "Ask the configured AI model (see ai_status) to carry out an editing request such as \"rotate pages 3 to 5\" or \"redact every email address\", and return the edits it proposes as steps (tool, args, why, destructive) WITHOUT changing the document. The model is sent the page text (at most 200 pages, cut to about 60,000 characters) and may only propose a fixed list of in-memory edits (rotate, delete, move, reverse, duplicate and insert pages, set the title, author, subject or keywords, fill or clear form fields, add text). Nothing that writes files, signs, prints or sends is ever proposed. Review the steps, then pass them to ai_edit_apply. An empty steps list means the model made no change; message says why. The page text goes only to your configured endpoint.")
            .ro()
            .with(schema(json!({ "doc": doc(), "instruction": { "type": "string", "minLength": 1, "maxLength": 4000, "description": "What to do, in plain language." },
                "base_url": { "type": "string" }, "model": { "type": "string" }, "api_key": { "type": "string" }, "provider": { "type": "string", "enum": ["endpoint", "chatgpt"], "description": "endpoint (default) or chatgpt: use the ChatGPT plan the user signed in to in the app (no API key); give model and chatgpt_session." }, "chatgpt_session": path_arg(), "config_file": path_arg(), "timeout_secs": { "type": "integer", "minimum": 1 } }), &["doc", "instruction"])),
        t("ai_edit_apply", "Apply AI-proposed edits", "Run the steps ai_edit_plan proposed (or a list you edited), in order, on the open document. Every step is checked against the allowed tools and its schema before the first runs; if one fails, the earlier ones are undone and the document is as it was. Each step is one or more ordinary undo steps (undo_steps counts them; edit_undo takes them back) and nothing is saved. Pass steps exactly as returned: [{tool, args}] without doc.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "steps": { "type": "array", "minItems": 1, "maxItems": 100, "items": { "type": "object", "properties": { "tool": { "type": "string" }, "args": { "type": "object" }, "why": { "type": "string" }, "destructive": { "type": "boolean" } }, "required": ["tool"] }, "description": "Steps from ai_edit_plan." } }), &["doc", "steps"])),
        t("text_extract", "Extract text", "Extract the text of some or all pages, in reading order. With rect, only the text inside that rectangle on each page, as Column select takes it: one row per visual line, side-by-side pieces (table cells) separated by a tab. With format \"html\", each page also carries html, the same text as Copy with formatting puts on the clipboard (paragraphs, bold, italic, size, colour and font family), and styles_incomplete when some styles had to be left out. With rect, the html is that text in line order, not split into the column's rows and cells. A page whose content was cut at the renderer's limits carries truncated: true; its text is incomplete. The HTML of one call is capped at 32 MiB in total; pages past the cap carry empty html with styles_incomplete. html_truncated is set when that cap is reached or when a page's own copy was cut at its span or size cap.")
            .ro()
            .cmd("edit.column_select")
            .with(schema(
                json!({
                    "doc": doc(), "pages": pages("to extract (default: all)"),
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "Column select: [x0, y0, x1, y1] in points from the top-left of the displayed page; a glyph counts when its centre is inside." },
                    "format": { "type": "string", "enum": ["text", "html"], "description": "text (default) or html: also return each page's text as formatted HTML." }
                }),
                &["doc"],
            )),
        t("text_find", "Find text", "Find a phrase (case-insensitive unless case_sensitive, whitespace-normalised), its words or a Boolean query, and return matches in page order with page and line rectangles in points (origin top-left). Reads growing batches, looking one match past the limit for a continuation. Failed pages do not discard readable matches: warnings contains up to 100 {page, error, error_truncated} entries (errors capped at 1024 UTF-8 bytes), warning_count counts failed pages, and warnings_truncated reports a capped list. complete is false after a page failure or when more matches exist; next is present when the match limit or the response text cap stops the search early. With stop_at_limit the search ends at the limit-th match instead of looking for one more, so a lone early match doesn't read the rest of the document.")
            .ro()
            .cmd("edit.find")
            .with(schema(json!({ "doc": doc(), "query": { "type": "string", "minLength": 1 }, "limit": { "type": "integer", "minimum": 1, "description": "Maximum matches (default 500). When another match exists, next holds start_page and skip to continue. complete is false for either additional matches or failed pages; an exhausted search with warnings has no next." },
                "start_page": { "type": "integer", "minimum": 1, "description": "Page to start searching from (default 1)." },
                "skip": { "type": "integer", "minimum": 0, "description": "Matches to pass over on start_page before returning any (default 0)." },
                "stop_at_limit": { "type": "boolean", "description": "Stop at the limit-th match without looking for another (default false). The answer then has stopped_at_limit; when true, complete is false and next is only where to resume, so following it may find nothing more." },
                "case_sensitive": { "type": "boolean", "description": "Match case (default false)." },
                "whole_words": { "type": "boolean", "description": "Whole words only (default false)." },
                "any_word": { "type": "boolean", "description": "Match any of the words of query, each on its own (default false; at most 64 words)." },
                "all_words": { "type": "boolean", "description": "Match all of the words: return nothing unless the document holds every word of query (default false)." },
                "boolean": { "type": "boolean", "description": "Read query as a Boolean expression: words and \"quoted phrases\" joined by AND, OR, NOT (upper case) and parentheses; words side by side are ANDed. Matches are listed only where the whole document (or file) satisfies it; words after NOT are never listed (default false)." },
                "stemming": { "type": "boolean", "description": "A term that is one English word also matches its plural, -ed and -ing forms (default false)." },
                "proximity": { "type": "integer", "minimum": 1, "maximum": 10000, "description": "With all_words: list only places where every word stands within this many words of the others, on one page or in one comment or bookmark." } }), &["doc", "query"])),
        t("text_find_folder", "Find text in a folder", "Search the text of every PDF in a folder (Edit > Advanced search, scope Folder), with the find bar's rules: whitespace-normalised, case-insensitive unless case_sensitive, whole_words: no letter or digit may adjoin a match. Reads the .pdf files directly inside folder (recursive: also its sub-folders), in path order, up to max_files (default and most 2000; files_capped says more were found). Returns files that have a match, each with its path, relative name, page count and matches {from (page, comment or bookmark), page (1-based), text, before, after, snippet}, until limit matches (default 500, most 5000; results_capped says more exist). A file that can't be searched, such as a password-protected, corrupt, oversized or linked one, is listed in skipped with its reason and never stops the search; links are not followed. A name that is not UTF-8 has path_lossy true: its path is shown with replacement characters. pages_failed counts pages whose text could not be read and pages_truncated pages whose text was cut at the renderer's limits (a match there may be missed), in files with or without matches. complete is false after a cap (files_capped, results_capped, listing_capped, bytes_capped: 4 GiB read), a sub-folder that could not be listed (listed in unlistable_folders, not in skipped), a failed or cut page, or a cancel. include_comments and include_bookmarks add, after each file's page matches, the comments (with their replies) and bookmark titles that hold the query: text is then the matching line or title. Documents are read from disk only: nothing is opened in the session or changed. folder must be inside --root.")
            .ro()
            .cmd("edit.advanced_search")
            .with(schema(json!({ "folder": { "type": "string", "minLength": 1, "description": "Folder to search (relative to --root when one is set)." },
                "query": { "type": "string", "minLength": 1 },
                "case_sensitive": { "type": "boolean", "description": "Match case (default false)." },
                "whole_words": { "type": "boolean", "description": "Whole words only (default false)." },
                "any_word": { "type": "boolean", "description": "Match any of the words: each word of query on its own, not the whole phrase (default false; at most 64 words)." },
                "all_words": { "type": "boolean", "description": "Match all of the words: list only files that hold every word of query (in their pages, or the comments and bookmarks searched), with the matches of each word (default false; at most 64 words)." },
                "boolean": { "type": "boolean", "description": "Read query as a Boolean expression: words and \"quoted phrases\" joined by AND, OR, NOT (upper case) and parentheses; words side by side are ANDed. Matches are listed only where the whole document (or file) satisfies it; words after NOT are never listed (default false)." },
                "stemming": { "type": "boolean", "description": "A term that is one English word also matches its plural, -ed and -ing forms (default false)." },
                "proximity": { "type": "integer", "minimum": 1, "maximum": 10000, "description": "With all_words: list only places where every word stands within this many words of the others, on one page or in one comment or bookmark." },
                "include_comments": { "type": "boolean", "description": "Search comments too (default false)." },
                "include_bookmarks": { "type": "boolean", "description": "Search bookmark titles too (default false)." },
                "recursive": { "type": "boolean", "description": "Also search sub-folders, to 32 levels (default false)." },
                "max_files": { "type": "integer", "minimum": 1, "maximum": 2000, "description": "Most PDFs to read (default 2000)." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 5000, "description": "Most matches to return in all (default 500)." } }), &["folder", "query"])),
        t("text_replace", "Replace text", "Find and replace (Edit text ▸ Replace): each match of find, with the find bar's rules (whitespace-normalised; case-insensitive unless case_sensitive; whole_words: no letter or digit may adjoin a match), is rewritten inside its own paragraph, which keeps its fonts, sizes and colours and rewraps; the replacement takes the style of the run it lands in. A longer replacement is measured in the paragraph's fonts and is not shrunk or hyphenated: one row grows right to the page's margin, then wraps; several rows keep their width and rows recognised as wraps (marked by PdfCraft, or at least two full-measure rows) are reflowed as one text when that needs no more rows, while ragged short lines, rows ending in a hyphen and turned text keep their rows. New rows go below and nothing else moves, so they can overlap what follows: grown counts the paragraphs that gained rows, with grown_rows and grown_by (points the longest now ends lower); warnings (an array, only when something grew or a stand-in font was used) says to check the page or undo; a replacement that used a stand-in font also adds substituted_fonts and missing_letters to the result, besides substitute_font_names; a word wider than the width overruns it. replace may be empty (deletes the match). all (default true) replaces every match on pages (default all) as one undo step; false only the first match the find bar shows (page text order; when no paragraph holds it nothing is replaced and it is reported as not_editable). Matches are left alone and counted in skipped_by when they span two paragraphs (spans_paragraphs), are invisible text over a scan (scanned_text), would need another font because the paragraph's own can't draw the new text (missing_glyphs: turn on substitute_fonts to replace anyway), the paragraph can't be rewritten (refused, with refusals), or the page text holds them outside any editable paragraph, such as form fields, comments or text inside a form XObject (not_editable, counted when all). substitute_fonts (default false) replaces those matches too, by rewriting the whole paragraph (not only the match) in the substitute font Edit text uses: a standard font matching the paragraph (Helvetica, Times or Courier) or a bundled face, so the paragraph's other words change face too. Such matches count as replaced; substituted is how many matches and substituted_paragraphs how many paragraphs were drawn that way, and substitute_font_names lists at least the fonts that stepped in (one name per paragraph is reported, so it can under-report). A page whose text can't be read is counted once as refused and named in refusals. Returns replaced, substituted, substituted_paragraphs, grown, skipped, skipped_by, the 1-based pages changed and whether the document changed.")
            .cmd("edit.replace")
            .with(schema(
                json!({
                    "doc": doc(), "find": { "type": "string", "minLength": 1 }, "replace": { "type": "string" },
                    "pages": pages("to search (default: all)"),
                    "case_sensitive": { "type": "boolean" }, "whole_words": { "type": "boolean" },
                    "substitute_fonts": { "type": "boolean", "description": "Replace in paragraphs whose font lacks letters of the new text by using a substitute font (default false: such matches are skipped as missing_glyphs)." },
                    "all": { "type": "boolean", "description": "Every match (default) or only the first." },
                }),
                &["doc", "find", "replace"],
            )),
        t("page_rotate", "Rotate pages", "Rotate pages by a multiple of 90 degrees (positive is clockwise): the listed pages (default all), filtered like Acrobat's Rotate Pages by subset (all, even, odd page numbers) and orientation (all, landscape, portrait). Undoable.")
            .cmd("page.rotate")
            .with(schema(
                json!({
                    "doc": doc(), "pages": pages("to rotate (default: all)"), "degrees": { "type": "integer" },
                    "subset": { "type": "string", "enum": ["all", "even", "odd"] },
                    "orientation": { "type": "string", "enum": ["all", "landscape", "portrait"] },
                }),
                &["doc", "degrees"],
            )),
        t("page_enhance_camera", "Enhance camera image", "Straighten a photographed document (Scan & OCR ▸ Enhance ▸ Camera image): the part of the page inside the four corners (x1, y1, … x4, y4 in top-left-origin points, any order, a convex quadrilateral; when omitted, the document's edges are found automatically, or an error says they could not be) is warped to an upright rectangle that replaces what the page shows, at the page picture's own resolution (at most 600 dpi). mode is how it looks: original, colour (default), greyscale or bw (black and white, stored losslessly). level (0–100, default 0) then cleans the photo up: even lighting so the paper turns white (casts, shadows, dark edges), more contrast, and from 60 no isolated specks; colour ink stays colour. For bw the level is the threshold (higher keeps fainter strokes black). The page's comments, links and bookmarks stay. Undoable.")
            .cmd("ocr.enhance_camera")
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1 },
                    "corners": { "type": "array", "items": { "type": "number" }, "minItems": 8, "maxItems": 8 },
                    "level": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "mode": { "type": "string", "enum": ["original", "colour", "greyscale", "bw"] },
                }),
                &["doc", "page"],
            )),
        t("page_enhance_scan", "Enhance scanned file", "Clean up scanned pages in place (Scan & OCR ▸ Enhance ▸ Scanned document). A page is a scan when its pictures cover at least half of it; the pictures covering at least a tenth of it are cleaned and written back into the same image objects at the same size and colour space (a JPEG stays a JPEG at quality 90, other grey/RGB images are stored losslessly, a 1-bit image stays 1-bit), so the page's invisible OCR text, comments, links and other content stay as they were, and an image drawn on several pages is cleaned once. level (0–100, default 50) is background removal: the paper's illumination is evened out so a grey, yellowed or unevenly lit background turns white, then the contrast is raised so faint strokes darken; colour ink stays colour. edge_shadows (default: on unless level is 0) lightens shadows along the scan's edges (book gutters, a copier's dark border). despeckle (default: from level 60) turns isolated dark specks white; it is the only change a 1-bit scan takes. Returns pages_cleaned (1-based), images (rewritten), not_scanned (pages that are no scan) and skipped ([{pages, name, reason}]: CMYK, indexed, JPEG 2000, JBIG2 or CCITT images, a scan drawn inside grouped Form artwork, broken data, or nothing to change). One undoable step; none when nothing changed.")
            .cmd("ocr.enhance")
            .with(schema(
                json!({
                    "doc": doc(),
                    "pages": pages("to clean up (default: all)"),
                    "level": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "edge_shadows": { "type": "boolean" },
                    "despeckle": { "type": "boolean" },
                }),
                &["doc"],
            )),
        t("page_delete", "Delete pages", "Delete pages. Undoable until saved.")
            .destructive()
            .cmd("page.delete")
            .with(schema(json!({ "doc": doc(), "pages": pages("to delete") }), &["doc", "pages"])),
        t("page_move", "Move pages", "Move pages so the first of them lands at position `to` (1-based, counted before the move). Undoable.").with(schema(
            json!({ "doc": doc(), "pages": pages("to move"), "to": { "type": "integer", "minimum": 1 } }),
            &["doc", "pages", "to"],
        )),
        t("page_reverse", "Reverse pages", "Reverse the order of pages among the positions they occupy: the listed pages (at least two), or the whole document when pages is omitted. Undoable.")
            .cmd("page.reverse")
            .with(schema(json!({ "doc": doc(), "pages": pages("to reverse (default: all)") }), &["doc"])),
        t("page_insert_blank", "Insert a blank page", "Insert a blank page so it becomes page `at`. Size defaults to the neighbouring page. Undoable.")
            .cmd("page.insert_blank")
            .with(schema(
                json!({ "doc": doc(), "at": { "type": "integer", "minimum": 1 }, "width": { "type": "number", "description": "Points." }, "height": { "type": "number", "description": "Points." } }),
                &["doc", "at"],
            )),
        t("page_insert_file", "Insert pages from a file", "Insert pages of another PDF so the first becomes page `at`. Its bookmarks come along, collapsed under one bookmark named after the file, placed among the document's bookmarks where the pages went. Undoable.")
            .cmd("page.insert")
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" }, "at": { "type": "integer", "minimum": 1 }, "pages": pages("of the source file (default: all)") }), &["doc", "path", "at"])),
        t("page_insert_image", "Insert pictures and files as pages", "Insert files as new pages so the first becomes page `at`, in the order given: what Edit > Pages > Insert pages from clipboard and Organize > Insert > Insert pages from the clipboard do with a copied picture or copied files. Each picture (PNG, JPEG, JPEG 2000, TIFF, GIF or BMP) is one page per image, at its own size (every page of a multi-page TIFF); a PDF brings all its pages, a .txt file becomes text pages, a .md file is laid out as doc_create does, and a Word, Excel, PowerPoint, OpenDocument or RTF file is converted to PDF first through an installed LibreOffice (macros off, linked content not updated; it takes seconds per file, and without LibreOffice the call fails saying so). All of it is one undo step. A file of another kind, one that can't be read or converted, or a PDF that can't be used fails the call and changes nothing. At most 100 files, 512 MB together. It does not read the system clipboard.")
            .cmd("page.insert_clipboard")
            .with(schema(json!({ "doc": doc(), "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 100 }, "at": { "type": "integer", "minimum": 1 } }), &["doc", "paths", "at"])),
        t("page_extract", "Extract pages", "Copy pages into a new PDF (links, bookmarks, fields and layers that belong to them come along). separate: true writes each page as its own file into out_dir; delete: true removes the pages from this document afterwards (undoable). A removal that would be refused (every page, a read-only document, permissions that refuse page changes) is refused first: nothing is written or opened. With separate, a file already in out_dir with a page file's name is never replaced: the call is refused, naming it, and nothing is written or removed from the document. If a page file cannot be written, the files this call wrote are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\").")
            .cmd("page.extract")
            .with(schema(
                json!({ "doc": doc(), "pages": pages("to extract"), "out": save_out.clone(), "open": open.clone(), "separate": { "type": "boolean" }, "out_dir": { "type": "string" }, "delete": { "type": "boolean" } }),
                &["doc", "pages"],
            )),
        t("doc_combine", "Combine files", "Combine files, in order, into one PDF (bookmarks are kept under one entry per file). Images (PNG, JPEG, TIFF, GIF, BMP, JPEG 2000), .txt files and Office documents (Word, Excel, PowerPoint, OpenDocument, RTF; through an installed LibreOffice) are made into PDFs first. pages optionally chooses each file's pages, in step with paths: a range such as \"1-3, 6\" or null for all pages. passwords, also in step with paths, opens encrypted files (the open password, or the permissions password where a file's security doesn't allow copying pages; null for none). The result is not encrypted. Passwords are never echoed back. groups, also in step with paths, splits a file around others: entries with the same number (they must name the same path) are one file, copied once, so it keeps one bookmark at its first page, its links and its form fields; null for a file of its own. A group uses its first entry's password. When two files' forms name the same field, field_conflicts says what happens: \"rename\" (the default) keeps the fields separate by renaming the later one (Text1 becomes Text1-1) and the result lists renamed_fields as [[old, new], …] — the scripts that came with the renamed fields are rewritten to use the new names; \"merge\" makes them one field, as before. reduce_size reduces the combined file's size when that makes it smaller (result reduced). pdfa converts it to PDF/A-2b; when it would not pass PdfCraft's checks it is left unconverted and the result has pdfa false and pdfa_error.")
            .cmd("page.combine")
            .with(schema(
                json!({
                    "paths": { "type": "array", "items": { "type": "string" }, "minItems": 2 },
                    "pages": { "type": "array", "items": { "type": ["string", "null"] } },
                    "passwords": { "type": "array", "items": { "type": ["string", "null"] } },
                    "groups": { "type": "array", "items": { "type": ["integer", "null"], "minimum": 0 } },
                    "field_conflicts": { "type": "string", "enum": ["rename", "merge"] },
                    "reduce_size": { "type": "boolean" },
                    "pdfa": { "type": "boolean" },
                    "out": save_out,
                    "open": open,
                }),
                &["paths"],
            )),
        t("doc_create_multiple", "Create PDF from multiple files", "Convert several files (PDFs, PNG/JPEG/JPEG 2000/TIFF/GIF/BMP images, .txt files, Office documents through an installed LibreOffice) to PDF in one run; page_size puts each image on a sheet of one size instead of a page as large as the image. mode \"combine\" (default) joins them, in order, into one PDF with a bookmark per file; pages optionally chooses each file's pages, in step with paths (a range such as \"1-3, 6\" or null). mode \"separate\" writes one PDF per file into out_dir (files that are already PDFs are skipped; a name already taken gets \" (2)\", \" (3)\" and so on; existing files are never overwritten, though a dangling link counts as a free name and is replaced; a file with no free name after 9,999 tries is reported as that file's error) and reports each file's result. In mode \"separate\", if a PDF cannot be written, the files this call wrote to a free name are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\"); a dangling link that was replaced stays, as the new file. Another process writing to the folder meanwhile is not guarded against.")
            .cmd("create.multiple")
            .with(schema(
                json!({
                    "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "mode": { "type": "string", "enum": ["combine", "separate"] },
                    "pages": { "type": "array", "items": { "type": ["string", "null"] } },
                    "out": save_out.clone(),
                    "open": open.clone(),
                    "out_dir": { "type": "string", "description": "Folder for mode \"separate\"." },
                    "page_size": { "type": ["string", "array"], "items": { "type": "number", "minimum": 3, "maximum": 14400 }, "minItems": 2, "maxItems": 2, "description": "For image files: put each image on a sheet of this size instead of a page as large as the image. A paper name (A4, Letter, Legal, Tabloid, A0-A6, ARCH A-E, ANSI C-E) or [width, height] in points, each between 3 and 14400 (the largest a PDF page may be); the image is scaled to fit and centred." },
                    "page_turn": { "type": "boolean", "description": "With page_size: turn the sheet to match each image's orientation, so a landscape photo gets a landscape page (default true)." },
                }),
                &["paths"],
            )),
        t("doc_split", "Split a document", "Split into several files written to out_dir: every N pages, before given pages, at top-level bookmarks (bookmarks: true; files named after them, repeated titles get -2, -3), or by file size (max_mb). Files are <name>-partK.pdf, or named by name_template. A part whose name is already taken by another part of this call gets -2, -3; a file already in out_dir with a part's name is never replaced: the call is refused, naming it, and nothing is written. If a part cannot be written, the parts this call wrote are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\"). Another process writing to the folder meanwhile is not guarded against.")
            .cmd("page.split")
            .with(schema(
                json!({ "doc": doc(), "every": { "type": "integer", "minimum": 1 }, "before": pages("that start a new part"), "bookmarks": { "type": "boolean" }, "max_mb": { "type": "number", "exclusiveMinimum": 0 }, "name_template": { "type": "string", "description": "Names each part (without .pdf) from the placeholders {name} (the document's file name without its extension), {bookmark} (the top-level bookmark on the part's first page, empty when there is none; it works with every, before and max_mb as well as bookmarks: true), {n} (part number from 1), {first} and {last} (its first and last page, from 1); {{ and }} are literal braces; an unknown placeholder, or a template over 1000 bytes, is refused. Characters other than letters, digits, space and -_.,() become _, every \"..\" becomes _, dots and spaces at either end go, a Windows device name (CON, PRN, AUX, NUL, COM0-9, LPT0-9, also with an extension) gets a _ in front, and the name is cut to 200 bytes, so a part always stays in out_dir. A closing .pdf in the template is not doubled. A name that is empty after that falls back to the default name. Equal names (compared without regard to case) get -2, -3." }, "out_dir": { "type": "string" } }),
                &["doc", "out_dir"],
            )),
        t(
            "bookmark_list",
            "List bookmarks",
            "The bookmarks in outline order, one page at a time: each with its path (1-based, as the other bookmark tools take it), title, target page and open state, its colour ([r, g, b], 0-1) and bold or italic style when it has them, and its children on the same page. next is the offset of the following page, or null at the end. Bookmarks nested deeper than 33 levels are not listed. Titles are read from a 16 MiB allowance per call: a title that does not fit what is left lists as empty (a later, shorter one may still list).",
        )
        .ro()
        .with(schema(
            json!({
                "doc": doc(),
                "offset": { "type": "integer", "minimum": 0, "description": "Where the page starts, counted from 0 (the previous page's next)" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Bookmarks in the page (default 100)" }
            }),
            &["doc"],
        )),
        t(
            "bookmark_add",
            "Add a bookmark",
            "Add a bookmark that goes to a page, under a parent bookmark (or at the top level), at a position. It goes to the top of the page, or to a place on it: `top` and `left` are points from the top-left of the displayed page (like the destination bookmark_list reports), each optional, and a coordinate left out keeps the reader's position that way. The zoom is kept. Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "title": { "type": "string", "minLength": 1 },
                "page": { "type": "integer", "minimum": 1 },
                "parent": path("Parent bookmark (omit for the top level)"),
                "position": { "type": "integer", "minimum": 1, "description": "1-based position among the parent's children (default: last)." },
                "top": { "type": "number", "minimum": -1000000, "maximum": 1000000, "description": "Points from the top of the displayed page." },
                "left": { "type": "number", "minimum": -1000000, "maximum": 1000000, "description": "Points from the left of the displayed page." }
            }),
            &["doc", "title", "page"],
        )),
        t(
            "bookmark_export",
            "Export bookmarks",
            "The bookmark tree, or the subtree at path, as a list of nodes bookmark_import takes back unchanged. A node has title, page (1-based, null when it goes nowhere), open, and when set view ({type, values}: a destination type from ISO 32000-2 §12.3.2.2 Table 149 and its values in PDF user space, as the file stores them), color ([r, g, b], 0-1), bold, italic and children. truncated is true when bookmarks nested deeper than 33 levels were left out, or a title did not fit the 16 MiB title allowance of the listing (its node then has an empty title). With out, the tree is also written there as a JSON file {\"bookmarks\": [...]}, with \"truncated\": true when that is so; out is overwritten.",
        )
        .destructive()
        .with(schema(
            json!({ "doc": doc(), "path": path("The bookmark whose subtree to export (omit for the whole outline)"), "out": path_arg() }),
            &["doc"],
        )),
        t(
            "bookmark_import",
            "Import bookmarks",
            "Add a tree of bookmarks, as bookmark_export gives it (bookmarks) or as a JSON file it wrote (file), under a parent bookmark (or at the top level) at a position, or with replace in place of the whole outline. A bookmark whose page this document lacks is kept without a destination and listed in unmapped (1-based paths into the given tree). A view takes exactly its type's values (XYZ 3, FitR 4, FitH/FitV/FitBH/FitBV 1, Fit/FitB none). Give exactly one of bookmarks and file. A title may be empty but not missing; a key a node does not have is refused. Every node is checked before anything is written: at most 100000 bookmarks, nested at most 33 levels counting the parent's. truncated is true when the file says its export left bookmarks out. Undoable.",
        )
        .destructive()
        .with(schema(
            json!({
                "doc": doc(),
                "bookmarks": { "type": "array", "items": { "type": "object" }, "minItems": 1, "description": "Nodes as bookmark_export returns them." },
                "file": path_arg(),
                "parent": path("Parent bookmark (omit for the top level)"),
                "position": { "type": "integer", "minimum": 1, "description": "1-based position among the parent's children (default: last)." },
                "replace": { "type": "boolean", "description": "Replace the document's bookmarks instead of adding to them (default false; leave parent out)." }
            }),
            &["doc"],
        )),
        t(
            "bookmark_copy",
            "Copy bookmarks from another document",
            "Copy the bookmarks of document from (or the subtree at path) into doc, by page number: under a parent bookmark (or at the top level) at a position, or with replace in place of doc's outline. A bookmark whose page doc lacks is kept without a destination and listed in unmapped (1-based paths into the copied tree). truncated is true when bookmarks nested deeper than 33 levels were left out of the copy. Undoable.",
        )
        .destructive()
        .with(schema(
            json!({
                "doc": doc(),
                "from": { "type": "integer", "minimum": 1, "description": "Id of the document to copy from." },
                "path": path("The bookmark whose subtree to copy (omit for the whole outline)"),
                "parent": path("Parent bookmark in doc (omit for the top level)"),
                "position": { "type": "integer", "minimum": 1, "description": "1-based position among the parent's children (default: last)." },
                "replace": { "type": "boolean", "description": "Replace doc's bookmarks instead of adding to them (default false; leave parent out)." }
            }),
            &["doc", "from"],
        )),
        t("bookmark_rename", "Rename a bookmark", "Change a bookmark's title. Undoable.")
            .with(schema(json!({ "doc": doc(), "path": path("The bookmark"), "title": { "type": "string", "minLength": 1 } }), &["doc", "path", "title"])),
        t("bookmark_delete", "Delete a bookmark", "Delete a bookmark and the bookmarks under it. Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "path": path("The bookmark") }), &["doc", "path"])),
        t("bookmark_move", "Move a bookmark", "Move a bookmark (with its children) under another parent, or within its level. Undoable.").with(schema(
            json!({ "doc": doc(), "path": path("The bookmark to move"), "parent": path("New parent (omit for the top level)"), "position": { "type": "integer", "minimum": 1, "description": "1-based position among the new parent's children, counted after the bookmark is removed (default: last)." } }),
            &["doc", "path"],
        )),
        t("bookmark_set_page", "Set a bookmark's page", "Point a bookmark at another page. Undoable.")
            .with(schema(json!({ "doc": doc(), "path": path("The bookmark"), "page": { "type": "integer", "minimum": 1 } }), &["doc", "path", "page"])),
        t("bookmark_set_url", "Set a bookmark's web address", "Make a bookmark open a web or email address (http, https or mailto) instead of what it does now, as the Bookmarks panel's Set web address does. An address a document may not ask to open is refused, with the reason. Undoable.")
            .with(schema(json!({ "doc": doc(), "path": path("The bookmark"), "url": { "type": "string", "minLength": 1 } }), &["doc", "path", "url"])),
        t(
            "bookmark_set_style",
            "Set a bookmark's style and colour",
            "Colour a bookmark's title and make it bold or italic (ISO 32000-2 §12.3.3: /C and /F), as bookmark_list reports them. Give any of color ([r, g, b], each 0-1; [0, 0, 0] is the default black), bold and italic; what is left out stays as it is. Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "path": path("The bookmark"),
                "color": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 1 }, "minItems": 3, "maxItems": 3 },
                "bold": { "type": "boolean" },
                "italic": { "type": "boolean" }
            }),
            &["doc", "path"],
        )),
        t(
            "bookmark_from_structure",
            "New bookmarks from structure",
            "Make bookmarks from the document's tagged headings (H, H1-H6), nested by level under a new first bookmark titled \"Untitled\". Fails if the document has no tagged headings. Returns the first page of the bookmark tree (see bookmark_list). Undoable.",
        )
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "bookmark_suggest",
            "Suggest bookmarks",
            "Propose a bookmark tree for the whole document, for review: its tagged headings (H, H1-H6) when it has them (source \"structure\"), or else headings found from how its text looks (source \"layout\"): short blocks set larger than the body text, or bold where the body is not, levelled by size without skipping a level, a heading set on several lines as one bookmark that goes to its top; captions such as \"Figure 3\" are left out. Reads the first 5000 pages for a layout suggestion; pages_read counts the pages whose text was read. truncated is true when headings may be missing: the document has more pages, a page's text could not be read, there were more than 10000 headings (the first 10000 are given), or the structure tree nests or branches too far to read whole. Changes nothing: bookmarks is in bookmark_export's form, so edit titles, remove entries or move them into or out of a bookmark's children to change the nesting, then apply it with bookmark_import (with replace to drop the existing outline), one undoable step. headings counts the suggested bookmarks; note says what to try when there are none. Needs the document to allow copying, as its text is returned.",
        )
        .ro()
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "text_styles",
            "List text styles",
            "The styles the document's text is set in, the largest first: font (without its subset tag), the size it is shown at in points, bold, italic, how many lines and pages use it, and the first line in it as a sample. For choosing the styles bookmark_from_text_styles makes bookmarks from (headings are usually the larger, rarer styles). Reads the first 5000 pages.",
        )
        .ro()
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "bookmark_from_text_styles",
            "New bookmarks from text styles",
            "Make bookmarks from the lines set in chosen text styles, for documents whose headings are not tagged: levels lists one style per bookmark level ({font, size, bold, italic} as text_styles gives them; sizes within a quarter point match), the first level 1, the next nested under the bookmark before it, and so on. A heading set on several lines is one bookmark, and each goes to the top of its heading. They go under a new first bookmark titled \"Untitled\". Fails if no text is set in the styles. Returns the first page of the bookmark tree (see bookmark_list). Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "levels": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 9,
                    "items": {
                        "type": "object",
                        "properties": {
                            "font": { "type": "string", "minLength": 1 },
                            "size": { "type": "number", "exclusiveMinimum": 0 },
                            "bold": { "type": "boolean" },
                            "italic": { "type": "boolean" }
                        },
                        "required": ["font", "size"]
                    }
                }
            }),
            &["doc", "levels"],
        )),
        t("page_number", "Number pages", "Label a range of pages (e.g. i, ii, iii for front matter, or A-1, A-2 for an appendix). Later pages keep their labels. Undoable.").with(schema(
            json!({
                "doc": doc(),
                "from": { "type": "integer", "minimum": 1 },
                "to": { "type": "integer", "minimum": 1 },
                "style": { "type": "string", "enum": ["decimal", "upper-roman", "lower-roman", "upper-alpha", "lower-alpha", "none"], "description": "Numbering style (default decimal; none = prefix only)." },
                "prefix": { "type": "string" },
                "start": { "type": "integer", "minimum": 1, "description": "Number of the first page in the range (default 1)." },
            }),
            &["doc", "from", "to"],
        )),
        t("form_fields", "List form fields", "Every interactive form field: name, type (text, checkbox, radio, combo, list, button, signature), value, options, page, rect (top-left-origin points) and rotation (0, 90, 180 or 270 degrees counterclockwise), read-only and required flags. A calculated field includes calculate: {op, fields} or {notation} as form_set_props takes them, or {script} for a custom Calculate script (set with form_set_script). Push buttons include caption (first widget's normal label) and captions [{widget, caption}] for all widgets (1-based). Radio groups include on_widgets, the 1-based numbers of the buttons that are on (buttons sharing an option tell apart only there). A check box whose widgets have different on states also lists them as options, and which one is checked (null when none). Combo and list boxes include selected: the 1-based positions in options of the selected ones, which tells apart options that share an export value. A combo or list box whose options were not read, because the form's /Opt arrays went over an allowance (1,000,000 entries or 16 MiB of text in all), has options [] and options_omitted: true; its value cannot be changed and its options cannot be edited, and it keeps its appearance. A field whose /V or /DV text was not read, because the form's values went over an allowance of 64 MiB of text in all, has value [] and value_omitted: true; it is not written, reset, exported or redrawn, and keeps its appearance.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "form_fill",
            "Fill in form fields",
            "Set several fields at once (one undo step). values maps field names (from form_fields) to: a string for text fields, combo boxes and radio groups (an option), true/false for check boxes (or one of a check box's options, to check that widget and clear the others), an array of strings for multi-select lists; {\"widget\": n} turns on button n (1-based) of a check box or radio group and never turns it off (to clear, use null for a radio group that allows it, false for a check box); of radio buttons sharing an option only that one is on unless the group has RadiosInUnison. A radio option is an export value as form_fields lists it in options; where one button's on-state name equals another button's export value, the export value wins, and an on-state name that no export value matches still selects its button. A radio option may also be a JSON number: a whole number names the option spelled as that integer (1, 1.0 and 1e0 all name \"1\"), any other number only an option spelled exactly as JSON prints it (1.5). A value that names no option is refused with the options listed. Appearances are regenerated so every viewer shows the values. Thai the field's font can't hold is drawn from PdfCraft's built-in Thai face (a build without one refuses it). Any other value whose characters the field's font can't draw (Chinese in a Helvetica field) is still saved; `warnings` in the result names the field and character: PdfCraft draws `?` there and asks other viewers to redraw the field from its value. `warnings` also lists the errors of the form's scripts that the change ran, including the messages that they were stopped or turned off.",
        )
        .with(schema(json!({ "doc": doc(), "values": { "type": "object", "description": "Field name → value." } }), &["doc", "values"])),
        t(
            "form_focus",
            "Move the focus into or out of a field",
            "A field gains (event enter) or loses (event exit) focus, as when someone clicks or tabs into or out of it, and the dynamic XFA form's enter or exit scripts for it run; on another form, the widget's own On Focus or On Blur JavaScript runs, if it has one (see also js_event). widget picks the radio button or copy of the field (1-based, default 1; see form_fields). What the scripts change is one undoable edit, and none when they change nothing. Changing a field's value (form_fill) runs its exit scripts already, so the next exit of that field doesn't run them again. Returns changed, and the scripts' alerts, console output, requests and errors.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string", "description": "Field name (from form_fields)." },
                "event": { "type": "string", "enum": ["enter", "exit"] },
                "widget": { "type": "integer", "minimum": 1, "description": "Widget of the field (1-based, default 1): a radio button of the group, or a copy of the field." },
            }),
            &["doc", "field", "event"],
        )),
        t("form_reset", "Clear form", "Reset fields to their default values: all of them, or only those listed. Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "fields": { "type": "array", "items": { "type": "string" } } }), &["doc"])),
        t(
            "form_add_field",
            "Prepare form: add a field",
            "Add a form field on a page. type: text, date, checkbox, radio, combo, list, button, image (a picture placeholder; fill it with form_set_image), signature. rect in points from the top-left of the displayed page [x0, y0, x1, y1]. name defaults to Acrobat's next free name (Text1, Check Box1, Group1, Dropdown1, List Box1, Button1, Image1, Signature1, Date1); a dotted name such as MASTER.first makes the field first under the parent field MASTER. Radio buttons join the radio group named by group (a new group otherwise) with the export value export. Returns the field's name. Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "page": { "type": "integer", "minimum": 1 },
                "type": { "type": "string", "enum": ["text", "date", "checkbox", "radio", "combo", "list", "button", "image", "signature"] },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "name": { "type": "string" },
                "multiline": { "type": "boolean" },
                "group": { "type": "string", "description": "Radio group to join." },
                "export": { "type": "string", "description": "Radio button export value (default Choice1)." },
                "options": { "type": "array", "items": { "type": "string" }, "description": "Combo box / list box items." },
                "editable": { "type": "boolean", "description": "Combo box accepts typed text." },
                "multi_select": { "type": "boolean" },
                "caption": { "type": "string", "description": "Button label." },
            }),
            &["doc", "page", "type", "rect"],
        )),
        t(
            "form_add_field_table",
            "Prepare form: add a table of text fields",
            "Divide rect into rows and columns of fields, one per cell, as one undo step. By default these are new text fields; source_field copies an existing text field or check box with its properties and value into independent fields. rect in points from the top-left of the displayed page [x0, y0, x1, y1]; rows 1-100 from the top; columns 1-50, or as many as names or widths list. Each column names its cells from its pattern in names: an N on its own after _ - / or : (price_N), # or {row} is the row number, {col} the column number, {seq} counts every cell along the rows, starting at first_row; with none of them the row number goes at the end. Rows count from first_row (default 1). Without names the columns are Table1_N, Table1_c2_N, … using the first free TableK. widths are relative (default equal); row_gap and column_gap are points between cells (default 0). Nothing is added if a cell would be under 4 points or a name would contain a period, repeat, or already exist; the error says which. Returns the fields' names. Undoable.",
        )
        .cmd("form.add.text_table")
        .with(schema(
            json!({
                "doc": doc(),
                "page": { "type": "integer", "minimum": 1 },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "rows": { "type": "integer", "minimum": 1, "maximum": 100 },
                "columns": { "type": "integer", "minimum": 1, "maximum": 50 },
                "names": { "type": "array", "items": { "type": "string" }, "description": "One name pattern per column." },
                "widths": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "description": "Relative column widths, one per column." },
                "row_gap": { "type": "number", "minimum": 0 },
                "column_gap": { "type": "number", "minimum": 0 },
                "first_row": { "type": "integer", "minimum": 0, "maximum": 99999 },
                "source_field": { "type": "string", "description": "Copy this existing text field or check box into each cell instead of creating blank text fields." },
                "source_widget": { "type": "integer", "minimum": 1, "description": "1-based widget of source_field (default 1)." },
            }),
            &["doc", "page", "rect", "rows"],
        )),
        t(
            "form_copy_field_grid",
            "Prepare form: copy a field into a grid",
            "Create multiple copies of a field (Acrobat: Create Multiple Copies): copy the field named field, of any type but a radio button, into a grid of rows by columns, as one undo step. The field itself stays and is the grid's first cell; the copies fill the rest of the grid below and to the right of it, row by row, each the field's own size, row_gap and column_gap points apart (default 0), laid out as the page is shown. Each copy is a field of its own with the same type, flags, options (a check box keeps its on state and starts off), look, default value and actions (a calculated copy joins the calculation order), and no value; a field with several widgets is copied from its first widget. The copies are named field_1, field_2, … along the rows (a field a.b gives a.b_1, still under a), or from pattern (item_N, {row}, {col}, {seq}: the row and column count from 1, and {seq} numbers the copies from 1 along the rows); names are trimmed, and a pattern's names may not contain a period. Nothing is copied if the field is not there or is a radio button, the grid is 1 by 1 or makes over 1000 copies (rows 1-100, columns 1-50), a copy would run off the page, a name would repeat or already exist; the error says which. Instead of field, fields lists several fields of one page to copy as one block: the first cell is the box around them, each keeps its place in it, its copies are named after it, and pattern is not allowed; give field or fields, not both. Returns the new fields' names (copy by copy of the block). Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string", "minLength": 1 },
                "fields": { "type": "array", "items": { "type": "string", "minLength": 1 }, "minItems": 1, "maxItems": 1000 },
                "rows": { "type": "integer", "minimum": 1, "maximum": 100 },
                "columns": { "type": "integer", "minimum": 1, "maximum": 50 },
                "row_gap": { "type": "number", "minimum": 0 },
                "column_gap": { "type": "number", "minimum": 0 },
                "pattern": { "type": "string", "minLength": 1 },
            }),
            &["doc", "rows", "columns"],
        )),
        t("stamp_custom", "Add a custom stamp", "Stamp a picture: a PDF page (file_page, default 1, kept as vector content in a form XObject) or an image file. Either centred at at [x, y] (points from the top-left of the displayed page) at its natural size, at most 200 pt, or fitted inside rect [x0, y0, x1, y1] (the same coordinates; each side 1–14400 pt), scaled to keep its shape and centred in the box. Like at, rect is not clipped to the page. Pass at or rect, not both. name labels it (default: the file name). line adds a text line under the picture with {name} (the author), {date} and {time} filled in now, as a dynamic stamp. Undoable.")
            .cmd("comment.stamp")
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1 },
                    "path": { "type": "string" },
                    "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "file_page": { "type": "integer", "minimum": 1 },
                    "name": { "type": "string" },
                    "author": { "type": "string" },
                    "line": { "type": "string", "maxLength": 200 },
                }),
                &["doc", "page", "path"],
            )),
        t("model_add", "Add a 3D model", "Add a 3D model (Acrobat: Rich Media ▸ Add 3D): the U3D or PRC file at path, recognised by its first bytes, as a 3D annotation in rect [x0, y0, x1, y1] (points from the top-left of the displayed page; each side 1–14400 pt; at most 256 MiB). Its poster, what prints and what readers show until the model is activated, is the picture at poster (a PDF page, poster_page default 1, or an image) fitted inside rect keeping its shape and centred; without poster, a frame labelled \"3D model\". activation: click (default), page_open or page_visible. name is its description (default: the file name). No views are added: readers open the model on its own default view. Undoable.")
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1 },
                    "path": { "type": "string" },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "poster": { "type": "string" },
                    "poster_page": { "type": "integer", "minimum": 1 },
                    "activation": { "type": "string", "enum": ["click", "page_open", "page_visible"] },
                    "name": { "type": "string" },
                }),
                &["doc", "page", "path", "rect"],
            )),
        t("form_set_image", "Set an image field's picture", "Show an image file (PNG, JPEG, TIFF, GIF or BMP) in an image field or button, scaled to fit and centred (what clicking an image field does). On an XFA form the picture is kept in its data too (base64, as Designer saves it) and the form shows it from there. Undoable.")
            .with(schema(json!({ "doc": doc(), "field": { "type": "string" }, "field_id": {"type":"integer","minimum":0,"maximum":281474976710655u64,"description":"Optional exact document-local identity from form_fields; requires matching field name."}, "path": { "type": "string" } }), &["doc", "field", "path"])),
        t(
            "form_set_props",
            "Field properties",
            "Change field properties: give field for one field, or fields for a list of unique field names (1–1000). A bulk change is atomic and one Undo step; an invalid or locked field leaves every field unchanged. Only the given properties change, and partial appearance changes preserve each field's other colours and font. name (rename: a dotted name such as MASTER.first is the full name and moves the field under those parent fields; a plain name renames it within its parent), rect (position), rotation and caption require a single field. A rename also renames the field in every script of the document that reads it (Keystroke, Format, Validate, Calculate scripts, widget triggers, push-button actions, link and bookmark actions, page and annotation page scripts, document-level scripts, the open action and document actions; names built at run time are not rewritten), in the same Undo step. formulas_updated lists the fields whose calculation changed, scripts_updated counts the scripts rewritten to use the new name, and built_names counts the scripts that read a name built at run time and so could not be checked. caption changes one push-button normal label (widget: 1-based index, default 1); an empty string clears it. Other widgets and icon-only layouts are preserved. General and Options: tooltip, read_only, required, multiline, max_length (0 = no limit), options (combo/list items), font_size (0 = auto), format, validate, calculate (Acrobat's native AF rules). Options: align (left, center, right), default (Reset form's value; check boxes/radio buttons use their on state, \"\" for off), flags { scroll, rich_text, password, file_select, spell_check, comb (needs max_length), sort, editable, multi_select, commit_immediately }, check_style (check boxes/radio buttons: check, circle, cross, diamond, square, star). rotation is 0, 90, 180 or 270 degrees counterclockwise; the field keeps its rectangle and its content turns inside it. Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string", "description": "The field's current name." },
                "fields": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 1000, "uniqueItems": true, "description": "Apply the same changes to these fields in one atomic edit. Use either field or fields." },
                "name": { "type": "string" },
                "tooltip": { "type": "string" },
                "export_value": { "type": "string", "description": "Checkbox/radio export value; preserves appearance states and selection. Requires a single field." },
                "caption": { "type": "string", "description": "Normal push-button label; an empty string clears it. Requires a single field." },
                "widget": { "type": "integer", "minimum": 1, "description": "Widget whose caption or export value changes (1-based, default 1). Requires caption or export_value. See form_fields.captions and export_values." },
                "read_only": { "type": "boolean" },
                "required": { "type": "boolean" },
                "multiline": { "type": "boolean" },
                "max_length": { "type": "integer", "minimum": 0 },
                "options": { "type": "array", "items": { "type": "string" } },
                "align": { "type": "string", "enum": ["left", "center", "right"] },
                "locked": { "type": "boolean", "description": "Lock the field's properties (only unlocking is accepted while locked)." },
                "default": { "type": "string" },
                "check_style": { "type": "string", "enum": ["check", "circle", "cross", "diamond", "square", "star"], "description": "Check boxes and radio buttons: the mark shown when on." },
                "flags": { "type": "object", "additionalProperties": { "type": "boolean" } },
                "font_size": { "type": "number", "minimum": 0 },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "Move/resize: points from the top-left of the displayed page." },
                "rotation": { "type": "integer", "enum": [0, 90, 180, 270], "description": "Widget rotation in degrees, counterclockwise. The field keeps its rectangle; its content turns inside it." },
                "appearance": { "type": "object", "description": "Appearance tab: border, fill, text_color (#RRGGBB, a name or \"none\"), width (0–12 points; 1 thin, 2 medium, 3 thick), style (solid, dashed, beveled, inset, underline), font (helvetica, times, courier)." },
                "format": { "description": "Format tab: {\"type\": \"number\", \"decimals\": 2, \"currency\": \"$\", \"separator\": 0-4, \"negative\": 0-3}, {\"type\": \"percent\"}, {\"type\": \"date\"|\"time\", \"pattern\": \"mm/dd/yyyy\"}, {\"type\": \"zip\"|\"zip4\"|\"phone\"|\"ssn\"}, {\"type\": \"mask\", \"mask\": \"AA-9999\"}, or \"none\"." },
                "validate": { "description": "Validate tab: {\"min\": 0, \"max\": 100} (either may be left out, or null) or \"none\"." },
                "calculate": { "description": "Calculate tab: {\"op\": \"sum\"|\"product\"|\"average\"|\"min\"|\"max\", \"fields\": [\"a\", \"b\"]}, {\"notation\": \"Price * Qty\"} (simplified field notation), or \"none\"." },
            }),
            &["doc"],
        )),
        t("form_tab_order", "Set the tab order", "Set the tab order of pages (default all): row (top to bottom, left to right; right to left in a document bound on the right), column, structure, or annotations (unspecified). Or order tabs manually: `field` with `move` earlier|later moves that field one place on its page. Without `order` or `field` it only reads. Returns the resulting order of fields (`tab_order`) and each page's tab order (`page_tabs`, as Page properties ▸ Tab Order shows it). Undoable.")
            .with(schema(
                json!({ "doc": doc(), "order": { "type": "string", "enum": ["row", "column", "structure", "annotations"] }, "pages": pages("to set (default: all)"), "field": { "type": "string" }, "move": { "type": "string", "enum": ["earlier", "later"] } }),
                &["doc"],
            )),
        t("form_calculation_order", "Read or set the calculation order", "The calculated fields in the order they calculate (Acrobat: Set Field Calculation Order), each with its `formula` (as form_fields shows calculate), the fields it reads (`reads`; a script's names built at run time aren't known) and its `issues`: missing_field (it reads `field`, which the form doesn't have, so it gets no value there), runs_too_early (it reads `field`, which calculates after it, so it shows a stale value), cycle (it reads `fields`, which read it back: no order fixes that, a formula has to change) and not_in_order (the PDF's order leaves it out, so other viewers may not calculate it) and built_names (its script also reads fields by names it builds at run time, which aren't checked). `extra` lists entries of the PDF's order that calculate nothing, up to 16 MiB of text in all (each entry costs its text and 24 bytes); `extra_omitted` counts the ones past that, which are not listed (0 for an ordinary form), and fix still removes them. Without a change it only reads. Changes, one at a time: `order` (these fields first, in this order, then the other calculated fields in their order), `field` with `move` earlier|later (one place), or `fix` true (only what must move moves, so every field calculates after the fields it reads, and the extra entries go). A change recalculates the form. Undoable.")
            .cmd("form.calculation_order")
            .with(schema(
                json!({ "doc": doc(), "order": { "type": "array", "items": { "type": "string" } }, "field": { "type": "string" }, "move": { "type": "string", "enum": ["earlier", "later"] }, "fix": { "type": "boolean" } }),
                &["doc"],
            )),
        t("doc_export_data", "Export comments or form data", "Write comments and/or form data to path; the extension picks the format: .xfdf or .fdf (comments and/or fields), .xml, .csv or .txt (form data). For an XFA form, .xml is its data alone (rooted at the form's root data node, as Acrobat exports it) and .xdp an XML Data Package holding the whole datasets. what: all (default), comments, fields. comments: [[page, index], …] as comment_list reports them writes only those comments, each with its replies, to an .xfdf or .fdf. The result lists left_out: the names of fields whose value was not read (the form's values went over an allowance of 64 MiB of text) and so are left out of the form data rather than written empty; an XFA form's .xml and .xdp write its datasets and leave none out.")
            .destructive()
            .with(schema(
                json!({
                    "doc": doc(),
                    "path": { "type": "string" },
                    "what": { "type": "string", "enum": ["all", "comments", "fields"] },
                    "comments": { "type": "array", "items": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2 }, "minItems": 1 }
                }),
                &["doc", "path"],
            )),
        t("doc_import_data", "Import comments or form data", "Import comments and/or field values from an XFDF, FDF, XML, CSV or tab-delimited text file (detected from its content), or the comments of another PDF, each onto the page with the same number (comments on pages past this document's last page are left out, with the replies to them). Comments with the same name are replaced; values go through the form's formats and validation. For an XFA form, an XDP, datasets or data XML file replaces the form's data: a laid-out form is laid out again from it (rows included) and its calculations run. Undoable. A CSV or tab-delimited table fills the form from its first row only. The result lists in `import_repairs` what this import left out (values the form refused, names no field has, further table rows, comments for pages the document lacks, comments taken without their appearance); the import fails instead only when the form refuses every value and no comment is taken.")
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" } }), &["doc", "path"])),
        t("form_copy_field", "Copy and paste a field", "Prepare form ▸ copy and paste: a new field of its own (its own name and value) with the field's type, flags, options, value, appearance and actions, on page, moved by dx and dy (points right and down on the displayed page, default 0). Every widget of the field is copied; a signature's value is not. Returns the new field's name (the next free one: Check Box1 → Check Box2). Undoable.")
            .with(schema(
                json!({ "doc": doc(), "field": { "type": "string" }, "page": { "type": "integer", "minimum": 1 }, "dx": { "type": "number" }, "dy": { "type": "number" } }),
                &["doc", "field", "page"],
            )),
        t("form_delete_field", "Delete a field", "Delete a form field and all its widgets, or with widget only that one: one radio button of a group (widget n is the nth of the radio group's options in form_fields), or one copy of a duplicated field. A field's last widget takes the field with it. Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "field": { "type": "string" }, "widget": { "type": "integer", "minimum": 1, "description": "Delete only this widget (1-based)." } }), &["doc", "field"])),
        t(
            "redact_mark",
            "Mark for redaction",
            "Mark content for redaction (nothing is removed until redact_apply). One of: rect [x0, y0, x1, y1] (points from the top-left of the displayed page) with page; find (text, every match); words (a list of words or phrases, every match of each; the result's matched_words says how many marks each made; at most 1000 entries of 256 characters, and a longer list or entry fails the call with nothing marked, never shortened); pattern (phone, email, credit-card, ssn, date, iban, sin (Canadian Social Insurance Number, Luhn-checked; nine plain digits only after a SIN label), ca-postal-code, nino (UK National Insurance number by format only, no checksum: two letters, six digits, a final A to D, in either case, with an optional single space or no-break space after the letters, between the digit pairs and before the final letter, all the same character; unallocated prefixes such as BG, GB, KN, NK, NT, TN, ZZ and the letters never used are not matched), tfn (Australian Tax File Number: nine digits as 3-3-3 with one consistent hyphen, space or no-break space, or plain after a label such as TFN or tax file number; the ATO weighted checksum must hold; the older eight-digit form is not matched), itin (US Individual Taxpayer Identification Number, by format only, no checksum: begins with 9, fourth and fifth digits 50 to 65, 70 to 88, 90 to 92 or 94 to 99, as 3-2-4 with one consistent hyphen, space or no-break space, or plain after a label such as ITIN), ein (US Employer Identification Number, by format only, no checksum: two digits, a hyphen and seven digits, the first two an IRS-listed prefix (01 to 06, 10 to 16, 20 to 27, 30 to 48, 50 to 68, 71 to 77, 80 to 88, 90 to 95, 98, 99), or nine plain digits after a label such as EIN or FEIN; no spaced form), fr-nir (French social security number with its two-digit key checked, together or in the groups 1-2-2-2-3-3-2 with spaces), es-id (Spanish DNI or NIE with its check letter, optionally with a hyphen or space, a DNI also as 12.345.678): every match, Search & Redact patterns); regex (your own regular expression, every match, on the page text with words and lines separated by one space; Rust regex syntax: linear-time, no look-around or back-references, case-sensitive unless (?i), at most 1024 bytes, more than 10000 matches on one page fail the call, matches of the empty string are refused) with optional validate (luhn, mod97, iban: keep a match only if its checksum holds); whole_pages: true. find and words accept case_sensitive and whole_words (both default false). pattern and regex accept keep_first and keep_last (0 to 64, default 0): partial redaction, leaving the first and last that many letters or digits of each match readable, so a card number can keep its last four digits; the box covers the rest of the match (a separator that would start or end the box is left out), a match with no more than that many letters or digits is not marked at all (unless it is on or over a picture, see below), and left_readable counts those (only the text under a box is removed, so this is not a way to hide the kept characters). A match on or over a picture (such as a scan with an invisible text layer, or any page with an image background), also one no longer than what would be kept, or one whose part to cover has no box, is marked whole, keeping nothing readable, because where its characters are is not known reliably; marked_whole counts those and warning says so. Select one page with page or multiple with pages (default all); do not pass both. rect requires page. overlay: text shown on the box once applied, or code_set (foia: U.S. FOIA (b)(1)(A)…(b)(9); privacy-act: U.S. Privacy Act (d)(5), (j)(1)…(k)(7)) with codes, shown as \"(b)(6), (b)(7)(C)\", or your own set: custom_code_set {id, name, codes} (validated; per call only, not saved) with codes picked from it; fill: box colour (default black). Undoable.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "page": { "type": "integer", "minimum": 1, "description": "Single page to mark; mutually exclusive with pages." },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "find": { "type": "string", "minLength": 1 },
                "words": { "type": "array", "items": { "type": "string", "minLength": 1 }, "minItems": 1, "maxItems": 1000 },
                "case_sensitive": { "type": "boolean", "description": "Match letter case for find or words (default false)." },
                "whole_words": { "type": "boolean", "description": "Match whole words for find or words (default false)." },
                "pattern": pattern_enum(),
                "regex": { "type": "string", "minLength": 1, "maxLength": 1024, "description": "Regular expression (Rust regex syntax), at most 1024 bytes (maxLength counts characters, the limit is bytes); every match is marked." },
                "validate": { "type": "string", "enum": ["luhn", "mod97", "iban"], "description": "With regex: keep a match only if its checksum is valid (spaces and hyphens ignored)." },
                "keep_first": { "type": "integer", "minimum": 0, "maximum": 64, "description": "With pattern or regex: leave this many letters or digits at the start of each match readable (default 0)." },
                "keep_last": { "type": "integer", "minimum": 0, "maximum": 64, "description": "With pattern or regex: leave this many letters or digits at the end of each match readable (default 0), e.g. 4 for the last four digits of a card number." },
                "whole_pages": { "type": "boolean" },
                "pages": pages("to search or mark (default: all); mutually exclusive with page, and not valid with rect"),
                "overlay": { "type": "string" },
                "code_set": { "type": "string", "description": "A built-in redaction code set: foia or privacy-act (or the id of custom_code_set)." },
                "custom_code_set": {
                    "type": "object",
                    "description": "Your own redaction code set for this call only (nothing is saved). The picked codes become the overlay text, in this set's order. code_set may be left out or name this id.",
                    "properties": {
                        "id": { "type": "string", "minLength": 1, "maxLength": 64, "pattern": "^[a-z0-9-]+$", "description": "a-z, 0-9 and hyphen, with a letter or digit; not foia or privacy-act." },
                        "name": { "type": "string", "minLength": 1, "maxLength": 128, "description": "No control or invisible formatting characters." },
                        "codes": { "type": "array", "items": { "type": "string", "minLength": 1, "maxLength": 128 }, "minItems": 1, "maxItems": 256, "description": "Distinct codes the overlay can draw (Western European characters; no control, invisible or line-break characters, no leading or trailing space), at most 16384 bytes together." }
                    },
                    "required": ["id", "name", "codes"],
                    "additionalProperties": false
                },
                "codes": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Redaction codes from code_set or custom_code_set, e.g. [\"(b)(6)\"]." },
                "fill": { "type": "string", "description": "#RRGGBB or a colour name." },
                "author": { "type": "string" },
            }),
            &["doc"],
        )),
        t("redact_folder", "Redact files in a folder", "Search every PDF of a folder for words and phrases, one built-in pattern, or a regular expression, and write a redacted copy of each file with a match into out (same sub-folders, name_Redacted.pdf). Originals are only read; nothing is overwritten; the redaction can't be undone in the copies. A file is skipped, with the reason, when the text of a page can't be read in full, or it is signed, protected or already holds redaction marks. Pages that draw a picture (scans, also under a stamp or an earlier text layer) are searched by text recognition too unless recognize_scans is false, and listed as recognized_pages: recognition can miss and misread, so check them by eye; the copies get no text layer. Pages with an unread picture, or with no text at all, are listed as unsearched_pages: check them too. still_holding counts bookmarks, comments, attachments and metadata of a copy that may still hold the text. A redacted file's whole_pictures_removed lists the pages (count is of pages) where a picture went whole from the copy because it couldn't be erased in part (a JPEG, JPEG 2000, inline or masked image, among others), perhaps with parts outside the marks; warnings says it too, so check those copies. remove_hidden true also removes hidden information from each copy (metadata, attachments, comments, bookmarks, hidden text and layers, links and scripts, private data; form fields are flattened); a file this can't be done to is skipped. pattern and regex accept keep_first and keep_last (0 to 64, default 0), as redact_mark does: that many letters or digits at the start and end of each match stay readable, so the last four digits of a Social Security number can be left. A match with no more than that many is NOT redacted and is counted as left_readable; a file holding only such matches gets no copy, with outcome left_readable (counted in all_left_readable). A match on or over a picture (also an earlier text layer over a scan), or found by text recognition only, is redacted whole because where its characters are is not known reliably; redacted_whole counts those. Both are also said in warnings. The text over each redaction is overlay, or code_set (foia or privacy-act, as redact_mark takes them) with codes, written as \"(b)(6), (b)(7)(C)\"; there is no custom_code_set here. Pass exactly one of words, pattern or regex.")
            .destructive()
            .cmd("redact.folder")
            .with(schema(
                json!({
                    "folder": { "type": "string", "minLength": 1, "description": "Folder with the PDFs (relative to --root when one is set)." },
                    "out": { "type": "string", "minLength": 1, "description": "Folder the redacted copies are written to; made if missing." },
                    "words": { "type": "array", "items": { "type": "string" }, "description": "Words or phrases to redact: at most 1000 entries of 256 characters; more or longer fails the call and nothing is redacted." },
                    "pattern": { "type": "string", "description": "A built-in pattern id, as redact_mark takes it (phone, email, credit-card, ssn, ...)." },
                    "case_sensitive": { "type": "boolean" }, "whole_words": { "type": "boolean" },
                    "recursive": { "type": "boolean", "description": "Also redact the PDFs of sub-folders (default false)." },
                    "remove_hidden": { "type": "boolean", "description": "Also remove all hidden information from the copies (default false)." },
                    "recognize_scans": { "type": "boolean", "description": "Search the pictures of pages by text recognition too (default true)." },
                    "overlay": { "type": "string", "description": "Text drawn over each redaction, such as an exemption code (one line, at most 200 characters; refused when it holds what is being redacted)." },
                    "code_set": { "type": "string", "description": "A built-in redaction code set: foia or privacy-act. Instead of overlay." },
                    "codes": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Redaction codes from code_set, e.g. [\"(b)(6)\"]; they become the text over each redaction." },
                    "regex": { "type": "string", "minLength": 1, "maxLength": 1024, "description": "A regular expression (Rust regex syntax), as redact_mark takes it, instead of words or pattern." },
                    "validate": { "type": "string", "enum": ["luhn", "mod97", "iban"], "description": "With regex: keep only matches whose check digits hold." },
                    "keep_first": { "type": "integer", "minimum": 0, "maximum": 64, "description": "With pattern or regex: letters or digits at the start of each match that stay readable." },
                    "keep_last": { "type": "integer", "minimum": 0, "maximum": 64, "description": "With pattern or regex: letters or digits at the end of each match that stay readable." },
                }),
                &["folder", "out"],
            )),
        t(
            "redact_apply",
            "Apply redactions",
            "Apply the redaction marks (all, or those on pages): text, images, vectors, comments and form fields under them are removed for good and boxes are drawn in their place. A verification pass fails the operation if anything readable remains. Document metadata (Info entries, the document's and pages' XMP) that repeats the removed text is removed too, and so is the document's and pages' XMP that carries a thumbnail (xmp:Thumbnails), a picture of the page as it was; when the document XMP goes, identification says what became of its PDF/A and PDF/UA claims (pdfa, pdfua: none, kept when written back in a packet holding only the identification, or lost). still_holding counts the places applying leaves as they are that still hold the removed text: bookmarks (titles), attachments (names, file names, descriptions), comments (text, rich text, subject or author of those that remain) and xmp (XMP on images, fonts, forms, annotations and other objects), with their total; doc_remove_hidden removes them. unsearched: true means the removed text couldn't be searched for, so every such place holding any text is counted. Some pictures can't be cleared in part, so a mark that touches one removes all of it: a JPEG, JPEG 2000 or inline image, an image with a mask or with data that can't be decoded (among others), and a scan or other picture painted through a tiling pattern. whole_pictures_removed lists the pages where more than the marked area may have gone that way (pages), with count the number of those pages, not of pictures (warnings says it too); edit_undo brings it back. Undoable until saved; the saved file no longer contains the content. The result's save_as is the document's name with _Redacted before the extension (contract.pdf gives contract_Redacted.pdf; a name that already ends in _Redacted is unchanged); pass it to doc_save as path to save under that name.",
        )
        .destructive()
        .with(schema(json!({ "doc": doc(), "pages": pages("whose marks to apply (default: all)") }), &["doc"])),
        t("redact_clear", "Remove redaction marks", "Remove every redaction mark without applying it. Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "doc_hidden_info",
            "Find hidden information",
            "What Remove Hidden Information would remove, by category (metadata, attachments, comments, form-fields, hidden-text, hidden-layers, bookmarks, links-actions-scripts, private-data: other applications' private data and prepress data, and PdfCraft's own signer label on form fields, see form_field_signer) with counts. A page that can't be read in full (its content streams don't decode, or they or a form they draw hold bytes the parser can't read or an inline image whose end is a guess) counts as one item of hidden-text and of hidden-layers: removing either category then fails on that page. With form-fields removed too, a field's appearance becomes page content and is read the same way, though it isn't counted here.",
        )
        .ro()
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "doc_remove_hidden",
            "Remove hidden information / Sanitize",
            "Remove the listed categories (see doc_hidden_info), or every category when none are listed (Sanitize Document). Fails when the listed categories hold nothing. Form fields are flattened so their values stay visible. The next save rewrites the whole file. Undoable until saved.",
        )
        .destructive()
        .with(schema(
            json!({
                "doc": doc(),
                "categories": { "type": "array", "items": { "type": "string", "enum": ["metadata", "attachments", "comments", "form-fields", "hidden-text", "hidden-layers", "bookmarks", "links-actions-scripts", "private-data"] } },
            }),
            &["doc"],
        )),
        t(
            "doc_audit_redactions",
            "Audit faux redactions",
            "Find faux redactions: opaque covers painted over text that is still extractable (filled rectangles, thick marker-style strokes, dark opaque Highlight annotations), text whited out under an opaque white rectangle, and /Redact annotations that were marked but never applied. Paint-order and colour-aware: a cover counts only when painted after the text and dark enough to hide it (page backgrounds and light shading are not flagged); a white rectangle over dark text is reported apart. Each finding reports the 1-based page, the kind (covered-text, hidden-under-white or unapplied-mark), the rectangle, and the hidden text. Fails closed: unreadable content is an error, never a clean bill. A properly applied redaction removes the text and never flags.",
        )
        .ro()
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("printers", "List printers", "The printers the system's print spooler knows (CUPS on macOS and Linux), with the default marked.").ro().with(schema(json!({}), &[])),
        t("print_color_profiles", "List printer colour profiles", "The RGB and grey ICC profiles installed on this computer that doc_print can convert the pages into (color_management app): name, path and color_space. Windows: the system colour folder; macOS: the ColorSync folders; Linux: the shared and per-user icc folders. CMYK profiles are left out: the printed pictures are RGB.")
            .ro()
            .with(schema(json!({}), &[])),
        t("printer_options", "List printer options", "A printer driver's own job options (CUPS: from its PPD), such as the paper tray, paper type or finishing: key, label, group, default and choices. Pass chosen values to doc_print as options. Empty on Windows, where the driver's preferences window holds them.")
            .ro()
            .with(schema(json!({ "printer": { "type": "string" } }), &["printer"])),
        t(
            "printer_papers",
            "List printer paper sizes",
            "The media sizes (names and dimensions in points) and default paper supported by a printer driver (CUPS: its PPD's, by the driver's names, the default being its *DefaultPageSize; a job on one, or on a standard size of one, is fed it under the PPD's own keyword). Pass printer: a name from printers, or \"default\".",
        )
        .ro()
        .with(schema(json!({ "printer": { "type": "string" } }), &["printer"])),
        t(
            "doc_print",
            "Print",
            "Print with Acrobat's Print dialog options, or save the print-ready PDF. pages: a range such as \"1-3, 6, 9-end\" (\"end\" is the last page; page labels allowed, \"(n)\" for the nth page whatever its label, unless a page is labelled exactly \"(n)\", since labels are looked up first; default all); subset odd/even (by page number, as Acrobat counts them: pages 2, 7-10 with even prints 2, 8 and 10, not every second page of the range); reverse. layout: fit (default), actual, shrink, custom (scale %), multiple (per_sheet 2/4/6/9/16, which turns the sheet to suit the grid, or a custom grid of cols across by rows down, each 1-99, on the sheet as oriented (auto prints portrait); order, border, auto_rotate; cut-stack order arranges single-sided sheets for cutting into piles and stacking left to right, top to bottom, keeping sheet order within each pile; duplex must be off), booklet (booklet_subset both/front/back, binding left/right; a booklet sets two-sided itself, as Acrobat does: both flips on the short edge, front or back prints one-sided), poster (scale %, overlap pt, cut_marks). marks (Acrobat's Marks and Bleeds, with a one-page-a-sheet layout: fit, actual, shrink or custom): a list of all, trim, bleed, registration, color_bars and page_info (document name, page n of N, date), drawn around each page on the printed copy only, in registration colour except the colour bars, at marks_weight points (0.1 to 4, default 0.25); the page is widened for them, so fit shrinks it to make room, and marks the document already has print once; not with as_image, color_management app or area. orientation auto/portrait/landscape; comments_forms document / document-and-markups (default) / document-and-stamps / form-fields-only; paper Letter/Legal/Tabloid, ARCH A/B/C/D/E1/E, ANSI C/D/E, A0/A1/A2/A3/A4/A5/A6, US #10 Envelope, a driver paper name from printer_papers, or dimensions \"<w>x<h>\"; when printer is given and paper is omitted, uses the printer's default paper if available; use layout actual for 100% in the print-ready PDF; printer drivers may still substitute paper or scale. Then path (save) or printer (a name or \"default\") with copies, collate, duplex off/long-edge/short-edge, grayscale, and options (driver options from printer_options, CUPS). color_management app (Acrobat's Color Handling, the app managing colours) prints the pages as images converted into color_profile with rendering_intent and black_point_compensation; turn the driver's own colour management off for that job, or the printer converts them again. The document's Will Print JavaScript action (/AA /WP) runs before the pages are made, so what it changes is printed (reported as will_print), and its Did Print action (/AA /DP) runs once the file is written or the job is queued (reported as did_print). A print that fails runs no Did Print action; neither runs when the document's permissions forbid printing. What either changes is a change to the open document, which is left with unsaved changes (the pages already made are not affected by Did Print). A runaway chain may take up to 256 actions of up to 10 seconds each per event. Any caller-supplied `media` option is replaced by the paper the document was laid out on.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "pages": { "type": "string" },
                "subset": { "type": "string", "enum": ["all", "odd", "even"] },
                "reverse": { "type": "boolean" },
                "use_presets": { "type": "boolean", "description": "Take pages, layout, duplex and copies left out from the document's print dialog presets (see doc_print_presets); what was applied is reported as presets_used (copies and two-sided only for a printer). A preset range past the last page is not applied." },
                "layout": { "type": "string", "enum": ["fit", "actual", "shrink", "custom", "multiple", "booklet", "poster"] },
                "scale": { "type": "number", "exclusiveMinimum": 0 },
                "per_sheet": { "type": "integer", "minimum": 1, "maximum": 256 },
                "cols": { "type": "integer", "minimum": 1, "maximum": 99, "description": "Custom pages per sheet: columns across the sheet; give rows too, and no per_sheet." },
                "rows": { "type": "integer", "minimum": 1, "maximum": 99, "description": "Custom pages per sheet: rows down the sheet; give cols too, and no per_sheet." },
                "order": { "type": "string", "enum": ["horizontal", "horizontal-reversed", "vertical", "vertical-reversed", "cut-stack"] },
                "border": { "type": "boolean" },
                "auto_rotate": { "type": "boolean" },
                "booklet_subset": { "type": "string", "enum": ["both", "front", "back"] },
                "binding": { "type": "string", "enum": ["left", "right"] },
                "creep": { "type": "number", "minimum": 0, "maximum": 10, "description": "Booklet creep compensation: points each sheet's pages move toward the fold, times the sheet's place from the outside (default 0)." },
                "overlap": { "type": "number", "minimum": 0 },
                "cut_marks": { "type": "boolean" },
                "marks": { "type": "array", "items": { "type": "string", "enum": ["all", "trim", "bleed", "registration", "color_bars", "page_info"] }, "description": "Printer's marks drawn around each page on the printed copy only (one page a sheet; not with as_image, color_management app or area)." },
                "marks_weight": { "type": "number", "minimum": 0.1, "maximum": 4, "description": "With marks: their line weight in points (default 0.25)." },
                "orientation": { "type": "string", "enum": ["auto", "portrait", "landscape"] },
                "comments_forms": { "type": "string", "enum": ["document", "document-and-markups", "document-and-stamps", "form-fields-only"] },
                "comment_summary": { "type": "boolean", "description": "Include a summary of the comments (Acrobat's Print option; default false): summary pages, as Summarize Comments writes them but only for comments on the printed pages (pages, subset and reverse decide which), follow the document's sheets, one per sheet on the same paper, turned as most of the sheets are, whatever the layout. Printed pages without comments print without one (comment_summary.skipped says so). Refused, before anything runs (the Will Print actions included) and whether or not there are comments, with booklet, poster, label, a selected area, as_image or color_management app (pictures), a document that withholds copying, or one that allows only low-resolution printing. Result: comment_summary {pages, comments}; sheets counts the summary pages." },
                "comment_summary_sort": { "type": "string", "enum": ["page", "author", "date", "type"], "description": "Order of the comment summary (default page); needs comment_summary." },
                "paper": { "type": "string", "description": "A paper name (US Letter, A4…) or a size of its own such as 8.5x14in, 210x297mm, 10x15cm or 612x792pt (1 to 200 inches a side). The paper the document is laid out on determines the `media` option sent to the printer; any caller-supplied `media` option in `options` is replaced by this paper." },
                "path": { "type": "string" },
                "printer": { "type": "string" },
                "copies": { "type": "integer", "minimum": 1, "maximum": 999 },
                "collate": { "type": "boolean" },
                "duplex": { "type": "string", "enum": ["off", "long-edge", "short-edge", "printer"], "description": "Two-sided printing (default off); printer uses the printer's current default: Windows sends its duplex setting when supported, otherwise preserves the driver default, including manual two-sided preferences; CUPS leaves the setting unspecified." },
                "grayscale": { "type": "boolean" },
                "area": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "Print a selected area: [x0, y0, x1, y1] in points from the top-left of the displayed page, of the one page in pages, sized by layout fit/actual/shrink/custom." },
                "as_image": { "type": "boolean", "description": "Print as image (Acrobat's Advanced Print Setup): every page rendered to a picture at dpi before it is placed on the paper, for printers that skip text, shading or transparency; the print is no longer searchable text, and with grayscale the pictures are grey, so the printer isn't asked for grayscale (a driver without that setting still prints them)." },
                "dpi": { "type": "number", "minimum": 72, "maximum": 600, "description": "Resolution for as_image (default 300)." },
                "black_only": { "type": "boolean", "description": "Print colours as black: the pages print as images (dpi applies) in pure black and white, every pixel that isn't white turned solid black, so a monochrome printer has no grey or colour to screen. Can't be combined with color_management app." },
                "options": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Printer driver options from printer_options: key → choice value. Any caller-supplied `media` option is replaced by the paper the document was laid out on." },
                "color_management": { "type": "string", "enum": ["printer", "app"], "description": "Who converts the colours: printer (default, the driver does) or app, which prints the pages as images (dpi, grayscale apply) converted from sRGB into color_profile." },
                "color_profile": { "type": "string", "description": "For color_management app: a name or file name from print_color_profiles, or the path of an RGB or grey ICC printer profile." },
                "rendering_intent": { "type": "string", "enum": ["perceptual", "relative", "saturation", "absolute"], "description": "For color_management app: how colours the printer can't reach are mapped (default relative colorimetric)." },
                "black_point_compensation": { "type": "boolean", "description": "For color_management app: map sRGB black onto the printer's darkest black, so shadows stay apart instead of clipping (default true; no effect with absolute)." },
            }),
            &["doc"],
        )),
        t("content_list", "List added content", "Text and images added with page_add_text/page_add_image (or Edit a PDF ▸ Add content), per page with a 1-based index, rect (points from the top-left of the page), and text style; text painted in gray or CMYK also has gray (its level) or cmyk ([c, m, y, k]).")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t(
            "page_add_text",
            "Add text to a page",
            "Add text as page content (not a comment). Place it with at [x, y] (top-left, points from the top-left of the displayed page) and width (wrap width, default 200), or rect. Newlines start new lines; long lines wrap. Style: font helvetica/times/courier, size, bold, italic, color (#RRGGBB or a name, painted in RGB) or, for print, gray (0 black to 1 white, painted in DeviceGray) or cmyk ([c, m, y, k], each 0 to 1, painted in DeviceCMYK; [0, 0, 0, 1] is 100 K black), one of the three, align left/center/right, char_spacing (points after each character). Text must be Western European (WinAnsi) characters, or Arabic, Hebrew or Thai when the build has their craft-fonts faces (drawn right to left where the text is); others are refused. It stays editable with content_update. Undoable.",
        )
        .cmd("edit.text")
        .with(schema(
            json!({
                "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "text": { "type": "string", "minLength": 1 },
                "list": { "type": "string", "enum": ["bulleted", "numbered", "lettered", "roman", "none"], "description": "Make every line of the text a list item with a bullet or a number before it, or take the markers off (none)." },
                "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "width": { "type": "number", "exclusiveMinimum": 0 },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "font": { "type": "string", "enum": ["helvetica", "times", "courier"] }, "size": { "type": "number", "minimum": 1, "maximum": 500 },
                "bold": { "type": "boolean" }, "italic": { "type": "boolean" }, "color": { "type": "string" },
                "gray": { "type": "number", "minimum": 0, "maximum": 1, "description": "DeviceGray level, 0 black to 1 white (instead of color)." },
                "cmyk": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 1 }, "minItems": 4, "maxItems": 4, "description": "DeviceCMYK [c, m, y, k], each 0 to 1 (instead of color); [0, 0, 0, 1] is 100 K black." },
                "align": { "type": "string", "enum": ["left", "center", "right", "justify"] },
                "aligns": { "type": "array", "maxItems": 4096, "items": { "type": "string", "enum": ["left", "center", "right", "justify", "inherit"] }, "description": "Each paragraph's (line's) own alignment, by index; inherit (or legacy null) follows align." },
                "char_spacing": { "type": "number", "minimum": -500, "maximum": 500, "description": "Points after each character." },
            }),
            &["doc", "page", "text"],
        )),
        t(
            "page_add_image",
            "Add an image to a page",
            "Add an image file (PNG, JPEG, TIFF, GIF, BMP) as page content: in rect (points from the top-left of the page), or centred at its natural size (shrunk to fit). Undoable; movable with content_update.",
        )
        .cmd("edit.image")
        .with(schema(
            json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "path": { "type": "string" }, "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 } }),
            &["doc", "page", "path"],
        )),
        t("content_update", "Edit added content", "Move/resize (rect), retype (text) or restyle (font, size, bold, italic, color or gray or cmyk as page_add_text takes them, align, char_spacing in points) an added item (page, index from content_list). Images: rotate (degrees, multiple of 90, counter-clockwise), flip_h / flip_v (toggle), crop [left, bottom, right, top] as fractions trimmed, image (a file that replaces the picture). Undoable.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 }, "text": { "type": "string" },
                    "font": { "type": "string", "enum": ["helvetica", "times", "courier"] }, "size": { "type": "number", "minimum": 1, "maximum": 500 },
                    "bold": { "type": "boolean" }, "italic": { "type": "boolean" }, "color": { "type": "string" },
                    "gray": { "type": "number", "minimum": 0, "maximum": 1, "description": "DeviceGray level, 0 black to 1 white (instead of color)." },
                    "cmyk": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 1 }, "minItems": 4, "maxItems": 4, "description": "DeviceCMYK [c, m, y, k], each 0 to 1 (instead of color); [0, 0, 0, 1] is 100 K black." },
                    "align": { "type": "string", "enum": ["left", "center", "right", "justify"] },
                    "aligns": { "type": "array", "maxItems": 4096, "items": { "type": "string", "enum": ["left", "center", "right", "justify", "inherit"] }, "description": "Each paragraph's (line's) own alignment, by index; inherit (or legacy null) follows align." },
                    "char_spacing": { "type": "number", "minimum": -500, "maximum": 500, "description": "Points after each character." },
                    "rotate": { "type": "integer" }, "flip_h": { "type": "boolean" }, "flip_v": { "type": "boolean" },
                    "crop": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 0.95 }, "minItems": 4, "maxItems": 4, "description": "Fractions trimmed: left, bottom, right, top. Left and right together, and bottom and top together, trim at most 0.95." },
                    "image": { "type": "string", "description": "Replace the picture with this file." },
                    "list": { "type": "string", "enum": ["bulleted", "numbered", "lettered", "roman", "none"], "description": "Make every line of the text a list item with a bullet or a number before it, or take the markers off (none)." },
                }),
                &["doc", "page", "index"],
            )),
        t(
            "content_copy",
            "Copy and paste added content",
            "Copy an added item (page, index from content_list) and paste it, as Edit ▸ Copy and Paste do: onto to_page of to_doc (by default its own page and document) as it is: a text box's text, font, size, colour, alignment and box; an image's picture, box, turns, flips and crop (within its document the same image object is drawn again; into another one the picture goes as its JPEG or JPEG 2000 file, or else a PNG, without a colour profile and with CMYK colours turned to RGB). It goes at at [x, y] (its top-left, points from the top-left of the page), else where it was, 18 points down and to the right past each copy of it already there; kept on the page. Refused when the source document doesn't allow copying. Returns the new item's page, index and rect. Undoable in the target document.",
        )
        .with(schema(
            json!({
                "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                "to_doc": { "type": "integer", "minimum": 1, "description": "The document to paste into (default doc)." },
                "to_page": { "type": "integer", "minimum": 1, "description": "The page to paste onto (default page)." },
                "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
            }),
            &["doc", "page", "index"],
        )),
        t("content_delete", "Delete added content", "Delete an added item (page, index from content_list). Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 } }), &["doc", "page", "index"])),
        t("link_list", "List links", "Every link: page, 1-based index (for link_edit/link_delete), rect (points from the top-left of the page), and where it goes (url, or to_page with its zoom). A relative url also has resolved_url, the address resolved against the document's base URI (catalog /URI /Base); a url PdfCraft would refuse to open on a click (no scheme such as https://, over 2,048 characters, a scheme other than http, https and mailto) is listed with blocked, saying why; a link active only in its /QuadPoints has active_areas, one rect per quadrilateral. With text_links: true, also the web and email addresses written as plain page text with no link over them, which the viewer opens on a click: page, rects (one per line), url, and blocked (why it won't open) when the link check refuses it. Only http, https and mailto addresses are found. At most 100 pages are read per call, from text_links_from (default 1); text_links_next_page then gives the page to continue from.")
            .ro()
            .with(schema(json!({ "doc": doc(), "text_links": { "type": "boolean" }, "text_links_from": { "type": "integer", "minimum": 1 } }), &["doc"])),
        t("link_open", "Open a linked PDF", "Follow a local GoToR link in PdfCraft: open the referenced PDF as a new document, respecting --root. page and index use link_list numbering. A named destination is looked up in the target, as the app does; one the target doesn't define is reported with a warning. Absolute file specifications require allow_absolute: true after reviewing the target; relative links need no opt-in. A GoToE link opens the PDF embedded in this document that it names (a child target), from the document itself.")
            .with(schema(
                json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 }, "password": { "type": "string", "description": "Optional password for the linked PDF." }, "allow_absolute": { "type": "boolean", "description": "Explicitly allow an absolute local GoToR target (default false). Existing validation and --root confinement still apply." } }),
                &["doc", "page", "index"],
            )),
        t("link_add", "Add a link", "Add a link over rect on page that opens url or goes to to_page, shown at zoom: fit_page (default), fit_width, fit_height, fit_visible, actual, inherit (keep the reader's zoom) or a percentage; position with a percentage goes to that point of the page. Appearance: visible (rectangle), color, width 1-3, highlight none/invert/outline/inset. Undoable.")
            .cmd("edit.link")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "url": { "type": "string" }, "to_page": { "type": "integer", "minimum": 1 },
                    "zoom": { "description": "fit_page, fit_width, fit_height, fit_visible, actual, inherit, or a percentage" }, "position": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] on to_page, points from its top-left: shown at the window's top-left; needs zoom as a percentage" },
                    "visible": { "type": "boolean" }, "color": { "type": "string" }, "width": { "type": "number" }, "highlight": { "type": "string", "enum": ["none", "invert", "outline", "inset"] },
                }),
                &["doc", "page", "rect"],
            )),
        t("link_edit", "Edit a link", "Change a link's rect, destination (url, or to_page and zoom as in link_add; a new to_page keeps the link's zoom, a zoom alone keeps its page; position as in link_add) or appearance. Undoable.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "url": { "type": "string" }, "to_page": { "type": "integer", "minimum": 1 },
                    "zoom": { "description": "fit_page, fit_width, fit_height, fit_visible, actual, inherit, or a percentage" }, "position": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] on to_page, points from its top-left: shown at the window's top-left; needs zoom as a percentage" },
                    "visible": { "type": "boolean" }, "color": { "type": "string" }, "width": { "type": "number" }, "highlight": { "type": "string", "enum": ["none", "invert", "outline", "inset"] },
                }),
                &["doc", "page", "index"],
            )),
        t("link_thread_action", "Link article action", "Read, set or remove the article (thread) action of link `index` on page `page` (1-based, as link_list gives them): an /A action /S /Thread (ISO 32000-2 12.6.4.7) that names one of the document's article threads (`thread` is the `index` article_threads lists plus 1, so the first thread is 1) and optionally one of its beads (`bead`, 1 to 256 along the thread). Leave out `thread`, `bead` and `remove` to only read; the result's thread_action says whether the link's action is a thread action, which thread and bead it names (1-based positions; null when /D or /B is missing or names none of the first 256 threads or 256 beads, or when /D is not a reference or an integer position), remote (the action has an /F, so its thread is in another file and thread and bead are not read), title (when /D is a text string, which the standard allows as a thread's title: the string, which is not matched against the threads, so thread stays null), has_next (the action has a /Next chain) and, for another kind of action, its name. `thread` (1 to 256, an entry of /Threads that is an indirect object) and `bead` (needs `thread`) set the action: it replaces whatever /A the link has, with its /Next chain and other entries, and takes /Dest out (the result's replaced says what was there: action, has_entry, destination and next, whether a /Next chain was dropped); `remove` true takes /A out only when it is a thread action, and otherwise changes nothing (changed false, no undo step). A set that repeats what the link has is written again as one more undo step. Each write is one undo step that needs permission to modify the document. PdfCraft does not follow the action: no viewer here goes to the thread, and no thread or bead is added by this tool.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "thread": { "type": "integer", "minimum": 1, "maximum": 256 },
                    "bead": { "type": "integer", "minimum": 1, "maximum": 256 },
                    "remove": { "type": "boolean" },
                }),
                &["doc", "page", "index"],
            )),
        t("link_named_action", "Link menu action", "Read, set or remove the menu-item (named) action of link `index` on page `page` (1-based, as link_list gives them): an /A action /S /Named (ISO 32000-2 12.6.4.12) whose /N names a menu item of the viewer. Leave out `name` and `remove` to only read; the result's named_action says whether the link's action is a named action (is_named), the menu item /N names when it is a name (name, cut at 127 bytes; any name is reported), whether it is one a set accepts (safe), has_next (the action has a /Next chain) and, for another kind of action, its name. `name` sets the action and must be one of NextPage, PrevPage, FirstPage, LastPage, Print (the four the standard defines and Print, which PdfCraft's form buttons run: five of the six names they run, SaveAs being left out because it opens a dialog and is not a standard name; Print is not allowed by PDF/A, which only allows the four page names, and a set does not check for that; nothing else is written): it replaces whatever /A the link has, with its /Next chain and other entries, and takes /Dest out (the result's replaced says what was there: action, has_entry, destination and next, whether a /Next chain was dropped); `remove` true takes /A out only when it is a named action, whatever its /N, and otherwise changes nothing (changed false, no undo step). A set that repeats what the link has is written again as one more undo step. Each write is one undo step that needs permission to modify the document. This tool does not run the action: following a link's named action is not implemented here (the viewer runs the menu item of a form button, not of a link), and the other menu items of Acrobat are not offered.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "name": { "type": "string", "enum": ["NextPage", "PrevPage", "FirstPage", "LastPage", "Print"] },
                    "remove": { "type": "boolean" },
                }),
                &["doc", "page", "index"],
            )),
        t("link_launch_action", "Link open-a-file action", "Read, set or remove the open-a-file (launch) action of link `index` on page `page` (1-based, as link_list gives them): an /A action /S /Launch (ISO 32000-2 12.6.4.6) whose /F names a file. Leave out `file` and `remove` to only read; the result's launch_action says whether the link's action is a launch action (is_launch), the file /F names (file: the string, or for a file specification dictionary its /UF else its /F; file_kind string or dictionary; cut at 255 characters, exact false when cut; url true when a dictionary's /FS is URL, so file is a URL), new_window (/NewWindow when a boolean), platform (a deprecated /Win, /Mac or /Unix entry with a value that is not null is present; a null value counts as none), has_next (a /Next chain) and, for another kind of action, its name. Any file is reported, but `file` sets one only if it is a relative path to a .pdf file (the kind the render crate reads from a launch: only letters, digits, . _ - space and /, up to 255 bytes, so no backslash, no colon (no drive or URL) and no shell characters; no leading / and no space at either end; no part between slashes that is empty, only dots or spaces (so no . or ..) or starts with -); `new_window` (with `file`) writes /NewWindow, and is left out of the action when not given. A set replaces whatever /A the link has, with its /Next chain, platform entries and other entries, and takes /Dest out (the result's replaced says what was there: action, has_entry, destination, next, platform); `remove` true takes /A out only when it is a launch action, whatever it launches, and otherwise changes nothing (changed false, no undo step). A set that repeats what the link has is written again as one more undo step. Each write is one undo step that needs permission to modify the document. PDF/A does not allow launch actions, and a set does not check for that. This tool does not run the action and cannot write one for a program or any other kind of file; link_list reports a link with this action only as other: Launch. A link to another PDF's page or destination is a different action (link_add, link_edit, link_list); this tool writes no destination.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "file": { "type": "string", "maxLength": 255 },
                    "new_window": { "type": "boolean" },
                    "remove": { "type": "boolean" },
                }),
                &["doc", "page", "index"],
            )),
        t("link_embedded_action", "Link embedded-file action", "Read, set or remove the go-to-an-embedded-file (GoToE) action of link `index` on page `page` (1-based, as link_list gives them): an /A action /S /GoToE (ISO 32000-2, go-to-embedded actions) whose /T target dictionary names a file and whose /D is the place in it. Leave out `embedded_file`, `target_page` and `remove` to only read; the result's embedded_action says whether the link's action is one (is_goto_embedded), its /T (has_target; relationship: the /R name, P for the parent document or C for a child; embedded_file: the /N string, the name of the file in /EmbeddedFiles, cut at 255 characters, exact false when it or a string /F is cut; has_annotation_target: a /P or /A is stored; has_nested_target: a nested /T is stored; the last two are not followed), its /D (destination_kind name, string or array, and destination_page, 1-based, when an array starts with an integer page index), file (a string /F; file_kind string or dictionary, a dictionary's name is not read), new_window (/NewWindow when a boolean), has_next (a /Next chain) and, for another kind of action, its name. A set is narrower than a read: `embedded_file` (the key of an attachment this document has now (a key of its /EmbeddedFiles name tree); only letters, digits, . _ - ( ) and space, up to 255 bytes, compared byte for byte with the stored key (a key stored as UTF-16 is not found), no space at either end, no leading -) with `target_page` (1 to 1000000) writes /D [page-1 /Fit] and /T << /R /C /N (name) >> and nothing else (no /F, /P, /A, nested /T or named destination), so it goes to a page of a file attached to this document. It does not check that the attachment is a PDF file or has that many pages. `new_window` (with both) writes /NewWindow, and is left out of the action when not given. A set replaces whatever /A the link has, with its /Next chain and other entries, and takes /Dest out (the result's replaced says what was there: action, has_entry, destination, next); `remove` true takes /A out, with any /Next chain, only when it is a GoToE action, and otherwise changes nothing (changed false, no undo step). A set that repeats what the link has is written again as one more undo step. Each write is one undo step that needs permission to modify the document. A set does not check whether the document is PDF/A (which limits embedded files and some actions). This tool does not run the action; link_list reports a link with this action only as other: GoToE. link_launch_action, link_named_action and link_thread_action do the same for other kinds of action, and link_add and link_edit write web, page and remote-document links.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "embedded_file": { "type": "string", "maxLength": 255 },
                    "target_page": { "type": "integer", "minimum": 1, "maximum": 1000000 },
                    "new_window": { "type": "boolean" },
                    "remove": { "type": "boolean" },
                }),
                &["doc", "page", "index"],
            )),
        t("link_media_action", "Link media action", "Read or remove the sound, movie, rendition or rich-media action of link `index` on page `page` (1-based, as link_list gives them): an /A action whose /S is Sound, Movie, Rendition or RichMediaExecute (compared byte for byte; the first two are deprecated in PDF 2.0). There is no set: this tool never writes a media action, because a document it writes must not start playback or carry a script. Leave out `remove` to only read; the result's media_action says whether the link's action is one (is_media; kind: sound, movie, rendition or rich_media_execute; action: the /S name, exact false when cut at 127 bytes or not valid UTF-8), a movie's /Operation name (operation), a rendition's /OP integer (rendition_op), whether a rendition has a /JS script stored (has_script; the script is not read), whether the action names what it acts on (has_target: /Annotation or /T of a movie, /AN of a rendition, /TA of a rich-media action; not followed), has_next (a /Next chain) and, for another kind of action, its name. An /S that is an indirect reference is not followed and reads as no action. `remove` true takes /A out, with any /Next chain, only when it is one of those four actions, and otherwise changes nothing (changed false, no undo step; a link with another kind of action, a JavaScript or a launch included, keeps it); the result's removed says what went (action, kind, next). The screen, movie or rich-media annotation an action points at is not touched. A removal is one undo step that needs permission to modify the document. PDF/A does not allow sound, movie or rendition actions, and this tool does not check for PDF/A. It does not play anything; link_list reports a link with such an action as other (the /S name), unless the link also has a /Dest, which it shows instead. link_launch_action, link_named_action, link_embedded_action and link_thread_action read, set and remove other kinds of action, and link_run_javascript runs a link's script.")
            .with(schema(
                json!({
                    "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 },
                    "remove": { "type": "boolean" },
                }),
                &["doc", "page", "index"],
            )),
        t("link_run_javascript", "Run a link's JavaScript", "Run the JavaScript action of link `index` on page `page` (1-based, from link_list: index is the link's place among the page's annotations), as clicking it does: event.type Link, event.name Mouse Up, event.target the document, this.pageNum the link's page, in the document's script realm. answers reply to its popup menus, response dialogs and alerts in order (null cancels a menu or response; missing answers do too); a menu with no items answers null without using one. Field changes and resetForm are one undoable step; a script that fails commits nothing and its requests are dropped. Returns alerts, console, requests (page, url, open_doc and others, never carried out), error and result.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 }, "answers": {"type":"array","maxItems":32,"items":{"type":["string","null"],"maxLength":4096}} }), &["doc", "page", "index"])),
        t("link_delete", "Delete a link", "Delete one link (page, index from link_list). Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "index": { "type": "integer", "minimum": 1 } }), &["doc", "page", "index"])),
        t("links_from_urls", "Create links from URLs", "Find web addresses (http://, https://, www.) in the text of every page and make them clickable links, leaving out text on a layer the viewer hides (layer_set). Returns the URLs. Undoable.")
            .cmd("edit.links_from_urls")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("links_remove", "Remove all links", "Remove every link in the document (or on the given pages). Undoable.")
            .destructive()
            .cmd("edit.remove_links")
            .with(schema(json!({ "doc": doc(), "pages": pages("whose links to remove (default: all)") }), &["doc"])),
        t("measure_distance", "Measure distance", "Add an undoable two-point distance annotation using the scale of the first point's viewport.")
            .cmd("measure.distance").with(measure_schema()),
        t("measure_perimeter", "Measure perimeter", "Add an undoable connected-line length annotation. To include a closing edge, repeat the first point at the end.")
            .cmd("measure.perimeter").with(measure_schema()),
        t("measure_area", "Measure area", "Add an undoable area annotation from a simple polygon. The last edge closes automatically.")
            .cmd("measure.area").with(measure_schema()),
        t("measure_angle", "Measure angle", "Add an undoable angle annotation: points are an arm end, the apex and the other arm end, plus an optional fourth point whose distance from the apex sets the arc radius (the arc stays in the smaller wedge, so it passes through that point only when the point lies inside it; default: half the shorter arm, at least 20 user units). The value is in degrees and ignores the scale; an angle under 0.05°, which would be labelled 0.0°, is refused. The saved polyline draws both arms and the arc.")
            .with(measure_schema()),
        t("measure_radius", "Measure radius", "Add an undoable radius annotation for the circle that best fits three or more points picked on it (Taubin fit, refined). The line runs from the centre to the rim; the scale's X and Y must agree.")
            .with(measure_schema()),
        t("measure_diameter", "Measure diameter", "Add an undoable diameter annotation for the circle that best fits three or more points picked on it (Taubin fit, refined). The line runs rim to rim through the centre; the scale's X and Y must agree.")
            .with(measure_schema()),
        t("measure_info", "Read a measurement", "Calculate a live distance, perimeter, area, angle between two arms, radius or diameter, deltas, angle and scale without adding an annotation. Incomplete paths are allowed; a radius or diameter needs three points on the circle and also reports the fitted circle (centre, radius and residual) in the same page coordinates as the points.")
            .ro().cmd("measure.info").with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},"points":measure_points(),"type":{"type":"string","enum":["distance","perimeter","area","angle","radius","diameter"]}}), &["doc","page","points"])),
        t("measure_list", "List measurements", "Saved measurement annotations with calculated values, scale and vertices in display coordinates. Measurements with unsupported imported formats (compound or fractional units, non-rectilinear scales) or invalid geometry are listed under unsupported with a reason.")
            .ro().with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1}}), &["doc"])),
        t("measure_scale", "Set or read a measurement scale", "Read the scale at a point, or add a rectangular viewport using a ratio (page_distance in page_unit on the page = distance in unit, e.g. 1 mm = 50 mm for a 1:50 plan; page_unit defaults to unit), units_per_point or two calibration points and their real-world distance. Existing measurements retain their original scales. Undoable.")
            .cmd("measure.scale").with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},"at":point(),"rect":{"type":"array","items":{"type":"number"},"minItems":4,"maxItems":4},"name":{"type":"string"},"unit":{"type":"string"},"precision":{"type":"integer","minimum":0,"maximum":6},"units_per_point":{"type":"number","exclusiveMinimum":0},"page_distance":{"type":"number","exclusiveMinimum":0},"page_unit":{"type":"string","enum":["pt","in","mm","cm"]},"points":measure_points(),"distance":{"type":["number","string"],"description":"Real-world length: a number in unit, or text as a drawing writes it (55 5/8\", 4'-7 1/2\", 12', 1200mm, 1.2 m); a unit the text names becomes the scale's unit."}}), &["doc","page"])),
        t("measure_snap", "Snap a measurement vertex", "Snap a point to vector paths, endpoints, midpoints or intersections. Coordinates and tolerance are in display points. Bounded extraction reports truncated geometry.")
            .ro().cmd("measure.snap").with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},"at":point(),"tolerance":{"type":"number","minimum":0,"maximum":10000},"endpoints":{"type":"boolean"},"midpoints":{"type":"boolean"},"intersections":{"type":"boolean"},"paths":{"type":"boolean"}}), &["doc","page","at"])),
        t("measure_export", "Export measurements as CSV", "Atomically write saved measurement values, labels, authors and scale ratios as spreadsheet-safe CSV. Returns how many unsupported measurements were left out.")
            .cmd("measure.export").with(schema(json!({"doc":doc(),"out":path_arg()}), &["doc","out"])),
        t("measure_groups", "List measurement groups", "Every measurement group (id, name) with the measurements in it (page and index as measure_list numbers them). Group 0 is the default: a measurement nobody moved is in it. read_only is true when the groups were saved by a newer version, hold more groups or entries than this version reads, or are damaged (a stored list or entry this version can't read, or one listed twice), and can't be changed.")
            .ro()
            .with(schema(json!({"doc":doc()}), &["doc"])),
        t("measure_group_add", "Add a measurement group", "Add an empty, named measurement group; returns its id as group. Names are unique, ignoring case. Undoable.")
            .with(schema(json!({"doc":doc(),"name":{"type":"string","minLength":1,"maxLength":256,"description":"At most 256 UTF-8 bytes after trimming."}}), &["doc","name"])),
        t("measure_group_rename", "Rename a measurement group", "Rename a measurement group, the default one (0) included. Undoable.")
            .with(schema(json!({"doc":doc(),"group":{"type":"integer","minimum":0},"name":{"type":"string","minLength":1,"maxLength":256,"description":"At most 256 UTF-8 bytes after trimming."}}), &["doc","group","name"])),
        t("measure_group_delete", "Delete a measurement group", "Delete a measurement group other than the default (0). A group with measurements in it is refused unless move_to names the group they go to. Undoable.")
            .destructive()
            .with(schema(json!({"doc":doc(),"group":{"type":"integer","minimum":0},"move_to":{"type":"integer","minimum":0}}), &["doc","group"])),
        t("measure_group_assign", "Move measurements to a group", "Move measurements (page and index from measure_list) into a measurement group; 0 puts them back in the default group. A member key other than page and index is refused, and so is anything that is not a measurement, or a measurement written inside its page's annotation list (it stays in the default group), or one the saved groups don't list yet whose shape can't be read (one already listed moves with its saved shape). One move adds at most 2^20 coordinates of new shapes to the saved groups; past that it is refused, so move fewer at once. Undoable.")
            .with(schema(json!({"doc":doc(),"group":{"type":"integer","minimum":0},"members":{"type":"array","minItems":1,"items":{"type":"object","properties":{"page":{"type":"integer","minimum":1},"index":{"type":"integer","minimum":1}},"required":["page","index"],"additionalProperties":false}}}), &["doc","group","members"])),
        t("comment_list", "List comments", "Every comment (annotation other than links, form widgets and pop-ups) with its page, index, id, type, author, text, date, rectangle, colour, review status, checkmark and replies (each with its own status and checkmark); the points that shape a line, polygon or callout, and a callout's text box. Annotations grouped with a comment (/RT /Group) are listed once, as that comment with its attributes, and named in its `group`. comment_delete deletes just the member named, as Acrobat does (Replace Text's strikeout and caret go together).")
            .ro()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1, "description": "Only this page." } }), &["doc"])),
        t(
            "comment_add",
            "Add a comment",
            "Add a comment as Acrobat's commenting tools do. Geometry is in points with the origin at the top-left of the displayed page, y down (as in page_render images at 72 dpi and text_find rects). \
             note: `at` [x, y] (icon top-left). stamp: `at` [x, y] (its centre) and `stamp`: approved, completed, confidential, draft, final, for comment, for public release, information only, not approved, not for public release, preliminary results, void, accepted, initial here, rejected, sign here, witness; dynamic: true for the dynamic approved/confidential/received/reviewed/revised stamps with a By … at … line. highlight/underline/strikeout/squiggly: `find` (text on the page to mark; every match with all: true) or `quads`. \
             rectangle/oval/textbox: `rect` [x0, y0, x1, y1]. line/arrow: `from`, `to`. Optional `endings` (two names: start, end) for a line, arrow or polyline, or one name for a callout: None, Square, Circle, Diamond, OpenArrow, ClosedArrow, Butt, ROpenArrow, RClosedArrow, Slash. An arrow without endings is None then OpenArrow. ink: `strokes` [[[x, y], …], …]. \
             polygon/cloud/polyline (connected lines): `points` [[x, y], …]. callout: `rect` (its text box), `to` (the point the arrow touches), optional `knee`. caret (inserted text): `at`, the insertion point on the baseline. replace (Replace Text): `find` or `quads` like highlight, `contents` the replacement. attachment: `path` (the file), `at`, optional `icon` (PushPin, Paperclip, Graph, Tag). Undoable. Thai in a text box or callout is drawn from PdfCraft's built-in Thai face (a build without one refuses it). Other text a text box, callout or stamp draws in the standard fonts that they can't draw (Chinese, Greek) is saved as typed and drawn as `?`; `warnings` in the result says so.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "page": { "type": "integer", "minimum": 1 },
                "type": { "type": "string", "enum": ["note", "highlight", "underline", "strikeout", "squiggly", "replace", "rectangle", "oval", "line", "arrow", "ink", "freehand_highlight", "textbox", "stamp", "polygon", "cloud", "polyline", "callout", "caret", "attachment"] },
                "path": { "type": "string", "description": "attachment: the file to attach." },
                "points": { "type": "array", "items": point(), "minItems": 2 },
                "knee": point(),
                "contents": { "type": "string", "description": "The comment text (what a text box shows)." },
                "author": { "type": "string" },
                "at": point(),
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "from": point(),
                "to": point(),
                "find": { "type": "string", "description": "Text on the page to mark up (case-insensitive)." },
                "all": { "type": "boolean", "description": "Mark every match of `find` on the page, not just the first." },
                "quads": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 8, "maxItems": 8 } },
                "stamp": { "type": "string" },
                "dynamic": { "type": "boolean" },
                "strokes": { "type": "array", "items": { "type": "array", "items": point() } },
                "icon": { "type": "string", "description": "note: Comment, Note, Help, Insert, Key, NewParagraph, Paragraph (the standard names), Check, Circle, Cross, CrossHairs, Star, RightArrow, UpArrow; attachment: PushPin, Paperclip, Graph, Tag." },
                "color": color(),
                "fill": color(),
                "opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The whole comment's opacity (its line or border's, where its fill or text has its own)." },
                "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The fill's own opacity: rectangle, oval, polygon, cloud, text box, typewriter text or callout." },
                "text_opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The text's own opacity: text box, typewriter text or callout." },
                "width": { "type": "number", "minimum": 0, "description": "Line width in points." },
                "border_shape": { "type": "string", "enum": ["rectangle", "oval", "circle"], "description": "A text box's or typewriter text's border shape: an oval or a circle goes around the text box." },
                "endings": { "type": "array", "items": { "type": "string", "enum": ["None", "Square", "Circle", "Diamond", "OpenArrow", "ClosedArrow", "Butt", "ROpenArrow", "RClosedArrow", "Slash"] }, "minItems": 1, "maxItems": 2, "description": "Line endings. Two names (start, end) for a line, arrow or polyline; one name for a callout." },
                "ortho": { "type": "boolean", "description": "line/arrow/polygon/cloud/polyline: hold each end or corner level or plumb with the one before, whichever is nearer (Shift while drawing)." },
                "font_size": { "type": "number", "exclusiveMinimum": 0 },
            }),
            &["doc", "page", "type"],
        )),
        t("comment_reply", "Reply to a comment", "Add a reply to a comment's thread. Undoable.").with(schema(
            comment_ref(json!({ "text": { "type": "string", "minLength": 1 }, "author": { "type": "string" } })),
            &["doc", "text"],
        )),
        t("comment_set_status", "Set a comment's status", "Set a comment's review status (Acrobat: Set status), recorded as a status reply. Undoable.").with(schema(
            comment_ref(json!({ "status": { "type": "string", "enum": ["none", "accepted", "rejected", "cancelled", "completed"] }, "author": { "type": "string" } })),
            &["doc", "status"],
        )),
        t("sign_list", "List and validate signatures", "Every signature field with its validation: status (valid, unknown = intact but the signer isn't trusted, invalid, unsigned), read_only (the form marks the field ReadOnly, so sign_document refuses it), signer and certificate, date, reason, location, certification level, page and rect, whether PdfCraft draws that state into the signature's own appearance as displayed (verdict_shown; never written to the file), the revision it covers and changes made after signing (none, allowed, disallowed), with Acrobat-style explanations.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("signature_audit_report", "Signature audit report", "A summary of the signatures of the open document, as PdfCraft's validator read them (the same validation as sign_list), for a record or a hand-over. Returns the document's name, page count, size and the SHA-256 of the document as PdfCraft holds it now (not necessarily the file on disk: unsaved_changes says there are changes not saved, changed_on_open that opening the file made PdfCraft add changes of its own, such as an XFA form's layout or data sync: the signatures were checked against those bytes, so changes after signing may include PdfCraft's own, and saving does not clear the flag; document_cut says the name was cut; stand_in_counted says the counts include a stand-in row for fields a too-large form kept unread), the counts of signatures (found, signed, valid, unknown, invalid), the number of trusted certificates, and, for each signature field, document timestamp or empty signature field (at most 50 are listed; truncated says there were more, the counts still cover all): field, kind (signature, document_timestamp, unsigned_field, or unread_fields for fields a too-large form kept the validator from reading), status, signer and certificate subject and issuer, the signing time written in the file (/M) and the signing time used for checks (a signed attribute, else /M; both claimed by the signer), any timestamp (for a signature its time is validated when its authority chains to the trusted list; for a document timestamp only when status is valid), hash algorithm, signature format, revision, whether the signature covers the whole file (covers_whole_file: true, false, or null when not determined; covers: whole_file, changes_allowed, changes_disallowed, not_determined when validation stopped before the changes were classified or could not compare the fields the signature locks, or not_applicable), changes_after_signing, certification level, page, reason and location, and the validator's own explanatory sentences (reasons; reasons_cut when more than 12 were left out). Status meaning (status_meaning): valid = the signature verified, the signer is trusted and no change it forbids follows; unknown = not shown invalid but not shown valid either (the signer is not trusted, or something could not be checked, including signatures PdfCraft cannot check yet); invalid = altered, not verifying or unreadable, signer certificate missing or revoked per revocation data in the file, or followed by changes it does not permit. Text taken from the file is cut at 240 characters (text_cut) and made one line. `checked` and `not_checked` say what was and was not done: only a signature's signer certificate is checked for revocation, and only from the file's /DSS when the signing time is known; timestamp authorities' certificates are not checked for revocation; nothing online is contacted; intermediate certificates are not checked for revocation, and revocation data archived inside the signature (adbe-revocationInfoArchival) is not read; who the signer really is is not checked; and nothing here says whether a signature has legal effect. The text is in English (language). A document whose structure could not be read is refused, since no signature was looked for. With `output` (a path inside the write root, not the document's own file; an existing file at output is replaced) the same facts are also written as a new PDF of plain text that says it is a summary generated locally and is not itself signed; a document with no signed signature is refused for output (the read returns an empty report). It changes nothing in the document and signs nothing; there is no screen for it yet.")
            .with(schema(json!({ "doc": doc(), "output": { "type": "string", "description": "Path of a new PDF to write the report to, inside the write root." } }), &["doc"])),
        t("signing_plan_set", "Set a signing plan", "Make or replace the local signing plan of a PDF: who is to sign, approve or only view it, in what order, and a message, kept in a file beside the PDF (<file name>.pdfcraft-sign.json, so a.pdf has a.pdf.pdfcraft-sign.json; the PDF is not changed; keeping the plan inside the PDF as an attachment is not built). It is a local record only: it does NOT send the document, notify anyone or collect signatures, and nothing is sent anywhere. Each recipient has a name (1 to 200 characters), an email address, a role (signer, approver or viewer; default signer) and an order number. Order numbers are 1, 2, 3 ... with none missing or repeated (or leave them all out for the list order); recipients take their turns one at a time, a viewer has no turn, and groups that sign in parallel are not supported. At most 50 recipients, a message of at most 2000 characters (it may hold line breaks and tabs; control, hidden and direction-changing characters are refused in it and in names and addresses), at least one signer or approver, no address twice (compared without regard to case). The email check is shallow: one @, no spaces, a dot in the domain, at most 254 bytes and a local part of at most 64 bytes; it is not checked that the address exists or can receive mail. Every argument is checked before anything is written, and a refused call writes nothing. If a plan already has a recipient who signed, approved, declined or was marked sent, replace must be true to discard that history (any other existing plan is replaced without it). The result says whether a plan was replaced (replaced) and whether it had history that is now gone (discarded_history). Times (created and each history entry's at) are seconds since 1970 from the host's clock, and 0 when it has none. A sidecar that is not a valid plan is refused and left alone. The result is the plan, its state (in_progress, completed, declined) and whose turn is next. Status is pending for everyone; `sent` exists in the file format but no tool here sets it.")
            .with(schema(
                json!({
                    "path": { "type": "string", "description": "A file path: the PDF the plan is about (it must exist and its name must end in .pdf). The plan is kept beside it, in <file name>.pdfcraft-sign.json." },
                    "recipients": { "type": "array", "minItems": 1, "maxItems": 50, "items": { "type": "object", "properties": { "name": { "type": "string" }, "email": { "type": "string" }, "role": { "type": "string", "enum": ["signer", "approver", "viewer"] }, "order": { "type": "integer", "minimum": 1 } }, "required": ["name", "email"], "additionalProperties": false } },
                    "message": { "type": "string", "description": "A note for the recipients, at most 2000 characters. Kept in the plan; nothing is sent." },
                    "replace": { "type": "boolean", "description": "Replace a plan in which a recipient signed, approved, declined or was marked sent." }
                }),
                &["path", "recipients"],
            )),
        t("signing_plan_get", "Read a signing plan", "Read the local signing plan kept beside a PDF: recipients, order, message, each recipient's status with its history, the plan's state (none, in_progress, completed, declined) and whose turn is next. It is a local record only: it does NOT send the document, notify anyone or collect signatures, and nothing is sent anywhere. Nothing is written. A sidecar that is not a valid plan is refused.")
            .ro()
            .with(schema(json!({ "path": { "type": "string", "description": "A file path: the PDF the plan is about (it must exist and its name must end in .pdf). The plan is kept beside it, in <file name>.pdfcraft-sign.json." } }), &["path"])),
        t("signing_plan_audit", "Compare a signing plan with the file's signatures", "Set the local signing plan beside a saved document against what the file shows, in one report that writes nothing. The plan is a local record somebody wrote down; the PDF is the evidence. Returns (a) the plan: its state, message and every recipient with order, role, status and history (what the plan says), (b) the file's signatures as signature_audit_report reads them (what the file proves: each signature's validity, signer, whether changes after signing are allowed or were found, and the validator's own sentences), and (c) a cross-check per recipient through the signer label on the signature fields (form_field_signer, compared without regard to case): for a recipient the plan marks signed, whether a signature labelled for them is in the file and validates (cross_check agrees, signature_present_not_shown_valid when it is there but the validator did not show it valid, signature_invalid, or plan_says_signed_but_no_signature); for a signer not marked signed, that no such signature exists (agrees) or that one does (signature_present_but_plan_not_signed); an approver or viewer is not_applicable. Every signature the plan does not account for is listed (unaccounted_signatures: no label, or a label for an address that is not a recipient). Where something could not be determined, for example a field whose label could not be read, a name shared by two fields, a signature list cut at its limit or fields a too-large form kept unread, the report says not_determined (and lists it in open_questions) and does not read it as none. consistent is true only when the plan and the file agree and nothing was left undetermined, false when problems lists a mismatch, null when only open_questions remain. It does NOT verify who a signer is (a label is text anyone can write and a certificate is not compared with an address: identity_checked is false), says nothing about legal effect, sends nothing and notifies nobody. Refused: a document with no file, with unsaved changes, that opening changed, whose file changed on disk since it was opened, with no plan beside it (signing_plan_set) or whose plan is not a valid plan, or a plan outside the read root. Nothing is written.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("signing_plan_advance", "Record a signing plan step", "Record in the local signing plan that the next recipient in order signed (a signer), approved (an approver) or declined. The plan goes in order, one recipient at a time: it refuses a recipient whose turn it is not, a viewer, an address not in the plan, a plan with no file, and a plan that is finished (everyone who signs or approves has done so, or someone declined), and a status that does not fit the role (a signer signs, an approver approves, either may decline). It is a local record only: it does NOT send the document, notify anyone or collect signatures, and nothing is sent anywhere. It writes down what you say happened; it does not look for a signature in the PDF. A refused call writes nothing. The result is the plan with the new status and the next recipient.")
            .with(schema(
                json!({
                    "path": { "type": "string", "description": "A file path: the PDF the plan is about (it must exist and its name must end in .pdf). The plan is kept beside it, in <file name>.pdfcraft-sign.json." },
                    "email": { "type": "string", "description": "The email address of the recipient whose turn it is." },
                    "status": { "type": "string", "enum": ["signed", "approved", "declined"] }
                }),
                &["path", "email", "status"],
            )),
        t("signing_plan_clear", "Clear a signing plan", "Delete the local signing plan kept beside a PDF (the PDF is not changed and nobody is told). Only a file that reads as a valid signing plan is deleted; any other file there is refused and left alone. With no plan, nothing happens (cleared is false). It is a local record only: it does NOT send the document, notify anyone or collect signatures, and nothing is sent anywhere.")
            .destructive()
            .with(schema(json!({ "path": { "type": "string", "description": "A file path: the PDF the plan is about (it must exist and its name must end in .pdf). The plan is kept beside it, in <file name>.pdfcraft-sign.json." } }), &["path"])),
        t("signing_plan_sign", "Sign as the next recipient of a signing plan", "Perform the next signer's turn of the local signing plan kept beside the document's file (signing_plan_set) in one step: it refuses unless the recipient `email` is the plan's next in order and a signer (an approver's turn is recorded with signing_plan_advance, status approved; this tool does not approve), finds the signature field labelled for that recipient (form_field_signer, compared without regard to case: exactly one unsigned signature field must carry the label, otherwise the call is refused and says why, unless `field` names the one to sign; a named field labelled for someone else is refused), signs it with the digital ID `id` (a .p12/.pfx path, or a keychain: or windows: reference, exactly as sign_document takes it, with its `password`, and optionally `reason`, `location`, `contact`, `appearance`, `labels` and `graphic`, which mean what they mean there) as an incremental update, so the bytes of earlier signatures stay in front of it, and has the validator read the signed file BEFORE anything is saved: every signature the document already holds must still be there and not worse (status, changes it forbids, changes that can still be checked: a recipient whose field is locked by an earlier signature's lock, or who follows a certification that allows no changes, is refused here) and the new signature must not be invalid. If that fails the call is refused naming why, and the document, its file and the plan are untouched. Only then is the signed file saved over the document's own file (atomically; the document must have a file, be saved first, and have no unsaved changes, because that file is replaced; no `out` is taken, and certify, page, rect and run_form_scripts are refused) and, last, the plan updated: the plan is read again, the recipient must still be next, and the step is written atomically. If the plan cannot be updated after the document was signed, the result has status `partial` (ok false, needs_attention true, signed true, plan_advanced false; over MCP it is also marked as an error) and a warning that says which: the document IS signed and saved; if the plan could not be written it still shows the recipient as next, and if it could not be used (it is gone, or changed or finished by someone else) this call did not change it; either way look at it with signing_plan_get, record the step with signing_plan_advance if it is still the recipient's turn, and do not sign again. If the open document cannot adopt the signed file the plan is still updated and the result is `partial` with plan_advanced true; reopen the file. A complete result has status `complete`, the new signature as sign_list reads it, the plan (as signing_plan_get) and the counts of signatures before and now. Like sign_document, signing saves the file, the document then shows the signed file, and the undo history is dropped (a signature cannot be undone); a refused call changes nothing (the file, the plan and the signatures stay as they were), and a call refused for not being the recipient's turn keeps the undo history. Nothing is sent and nobody is notified, and the plan is a local record. Signing uses a person's credential: use only a digital ID and password that the person gave you for this signing, and ask before each call. The file this call replaces must still be the file the document was opened from: if it changed on disk since (another copy signed it, say) the call is refused with 'the file changed on disk since it was opened; reopen it' (checked within one session, just before the write; a write by another program in the moment before the rename is not detected). With `pdfcraft-cli run` a partial result also makes the run fail (non-zero exit, a script stops at that step, a report marks it error) with the JSON body kept. A field with signing scripts (preSign or postSign) is refused; sign it with sign_document and record the step with signing_plan_advance. The plan does NOT check who holds the digital ID: the signature's certificate is not compared with the recipient's address (identity_checked is false), so whoever gives an ID signs as the recipient. A recipient-limited signing view and a screen for this are not built; signing_handoff_export and signing_handoff_import carry the document and its plan to another folder.")
            .destructive()
            .with(schema(
                json!({
                    "doc": doc(),
                    "email": { "type": "string", "description": "The email address of the recipient whose turn it is (the plan's own address, compared without regard to case)." },
                    "id": { "type": "string", "description": "Digital ID file (.p12 / .pfx), keychain: reference on macOS, or windows: reference on Windows, as sign_document takes it." },
                    "password": { "type": "string", "description": "The password of the digital ID file. Use only a password the person gave you for this signing." },
                    "field": { "type": "string", "description": "The signature field to sign, when the recipient does not have exactly one unsigned signature field labelled for them." },
                    "reason": { "type": "string" },
                    "location": { "type": "string" },
                    "contact": { "type": "string" },
                    "background": { "type": "string", "description": "As sign_document: a PNG or JPEG logo shown faded behind the visible signature." },
                    "graphic": { "type": "object", "description": "As sign_document: exactly one of image, text or strokes; needs the field to be visible.", "minProperties": 1, "maxProperties": 1 },
                    "appearance": { "type": "object", "description": "As sign_document: what a visible signature shows." },
                    "labels": { "type": "object", "description": "As sign_document: the words of a visible signature's labels." }
                }),
                &["doc", "email", "id"],
            )),
        t("signing_handoff_export", "Export a signing hand-off package", "Export the local signing plan's hand-off package: ONE new zip holding the document's PDF exactly as it is saved on disk (document.pdf), the plan kept beside it (plan.json, as signing_plan_get reads it) and a small manifest (manifest.json: a format version, the PDF's file name, its SHA-256 and size, the plan file's SHA-256, and the plan's recipients, order and statuses), so the pair can travel by mail or a shared folder and be put back with signing_handoff_import. The zip is written atomically inside the write root and must be new: an existing file at `path` is refused and left alone. Refused, with nothing written: a document with no file, with unsaved changes (save it first), that opening changed (a repair or a form layout), whose file changed on disk since it was opened, or with no plan beside it (signing_plan_set), and an output outside the write root or not ending in .zip. A document signed with signing_plan_sign is exported as it is, signatures included. The package holds no digital ID, password or other secret, and it is NOT signed or encrypted: the hashes (of the PDF and of the plan) catch damage or a change to either, not a person who changes the PDF or the plan and the manifest together. It does not send anything, notify anyone or collect signatures; the PDF and the plan are not changed.")
            .destructive()
            .with(schema(
                json!({
                    "doc": doc(),
                    "path": { "type": "string", "description": "A file path: the new zip to write, inside the write root. Its name must end in .zip and it must not exist." }
                }),
                &["doc", "path"],
            )),
        t("signing_handoff_import", "Import a signing hand-off package", "Import a hand-off package made by signing_handoff_export: read the zip at `path` (inside the read root), check it, and write the PDF and its plan side by side into `folder` (inside the write root; made when missing), with the file names the plan expects (the PDF under its original name, the plan as <name>.pdfcraft-sign.json), so signing_plan_get, signing_plan_sign and the other plan tools work on it there. The result is the plan (as signing_plan_get) with the next recipient. Checked before anything is written, and each failure writes nothing: the archive holds exactly manifest.json, document.pdf and plan.json (a path with a folder part, `..`, a drive or an absolute name, a duplicate name, another entry or more than three entries is refused), each entry stays within a size cap (the manifest 64 KiB, the plan 1 MiB, the PDF 512 MiB) counted on the bytes that really come out, so a small archive that expands hugely is refused; the manifest is a hand-off manifest of format version 1 (another version is refused); its file name is one plain name ending in .pdf; the PDF is a PDF whose size and SHA-256 match the manifest; the plan's SHA-256 matches the manifest and the plan is a valid signing plan that matches what the manifest says; the manifest is checked before the plan or the PDF is read out of the archive. Files are never overwritten: if the PDF or its plan already exists in `folder` the call is refused and nothing is written. The package is not signed or encrypted, so the hashes (of the PDF and of the plan) catch damage or a change to either, not a person who changed the PDF or the plan and the manifest together; and the signatures inside the PDF are NOT validated by this call (signatures_checked is false): open the file and read them with sign_list. It does not send anything, notify anyone or collect signatures.")
            .destructive()
            .with(schema(
                json!({
                    "path": { "type": "string", "description": "A file path: the hand-off zip to read, inside the read root." },
                    "folder": { "type": "string", "description": "A folder path inside the write root where the PDF and its plan are written (made when missing). Neither file may exist there." }
                }),
                &["path", "folder"],
            )),
        t("sign_id_create", "Create a digital ID", "Create a self-signed digital ID and save it as a new password-protected .p12 file; an existing file is never replaced (Acrobat: Configure a new digital ID ▸ Create a new digital ID ▸ Save to file). Default key: 2048-bit RSA, valid 5 years.").with(schema(
            json!({
                "name": { "type": "string", "minLength": 1 },
                "organization": { "type": "string" },
                "unit": { "type": "string" },
                "email": { "type": "string" },
                "country": { "type": "string", "description": "Two-letter country code." },
                "key": { "type": "string", "enum": ["rsa2048", "rsa3072", "rsa4096", "p256"] },
                "years": { "type": "integer", "minimum": 1, "maximum": 50 },
                "password": { "type": "string", "minLength": pdfcraft_engine::sign::pkcs12::MIN_PASSWORD_CHARS },
                "path": { "type": "string", "description": "The .p12 file to write." },
            }),
            &["name", "password", "path"],
        )),
        t("sign_windows_ids", "List Windows store digital IDs", "Windows: signing identities in the Current User Personal certificate store (certificate details and the windows: reference sign_document takes). Private keys remain in CNG; Windows may ask permission to use them. `unusable` lists the store's other certificates with why they can't sign (no private key, an unsupported key type, a key CNG can't open).")
            .ro()
            .cmd("sign.digital")
            .with(schema(json!({}), &[])),
        t("sign_keychain_ids", "List Keychain digital IDs", "macOS: the signing identities in the user's keychains (certificate details and the keychain: reference sign_document takes). The private keys stay in the Keychain, which may ask the user to allow their use.")
            .ro()
            .cmd("sign.digital")
            .with(schema(json!({}), &[])),
        t("sign_document", "Sign a document", "Sign with a digital ID (a .p12/.pfx path, or on macOS a Keychain identity: \"keychain:<common name or fingerprint>\" from sign_keychain_ids, or on Windows a store identity: \"windows:<common name or fingerprint>\" from sign_windows_ids) and save the signed file to `out` (signing always saves, as in Acrobat; the document then shows the signed file). Sign an existing empty signature field (`field`), or a new one on `page` at `rect` (omit rect for an invisible signature). certify: no_changes, form_fill or comments makes a certification signature. lock_fields: true (not with certify) locks the form fields with this signature (FieldMDP): a later change to any of them makes it invalid; a list of field names locks only those (each must be a form field other than a signature field). The document's other empty signature fields stay open for other signers. Signing a signature field that an earlier signature's lock covers is refused, naming that signature. Signing a document certified with no_changes is refused, and so is certify on a document that already holds a signature. graphic shows a picture where the signer's name would be large (Acrobat: Configure Signature Appearance): {\"image\": path} (PNG or JPEG), {\"text\": name} (typed in the Fill & Sign script font) or {\"strokes\": [[[x, y], …], …]} (y up, the drawing pad 1 wide); it needs a visible signature. appearance chooses what a visible signature shows (default: name, date and labels; reason, location and distinguished_name are off unless turned on). labels gives the words of its labels, e.g. in another language (default English: \"Digitally signed by\", \"DN: \", \"Reason: \", \"Location: \", \"Date: \"; include the separator); each must be in Western European characters (Windows-1252), the only ones the signature's font draws, or the call is refused naming the label and character. PAdES B-B, SHA-256 (SHA-384 for P-384 keys). On a dynamic (XFA) form, run_form_scripts: true runs the field's own signing scripts: preSign just before signing, so what it changes is signed too (form_scripts.changed lists each field it changed, with the values before and after), and postSign after, left unsaved. Without it they don't run, and form_scripts.skipped says the field has them.")
            .cmd("sign.digital")
            .with(schema(
                json!({
                    "doc": doc(),
                    "id": { "type": "string", "description": "Digital ID file (.p12 / .pfx), keychain: reference on macOS, or windows: reference on Windows." },
                    "password": { "type": "string" },
                    "field": { "type": "string" },
                    "page": { "type": "integer", "minimum": 1 },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "reason": { "type": "string" },
                    "location": { "type": "string" },
                    "contact": { "type": "string" },
                    "certify": { "type": "string", "enum": ["no_changes", "form_fill", "comments"] }, "lock_fields": { "type": ["boolean", "array"], "items": { "type": "string" } },
                    "background": { "type": "string", "description": "A PNG or JPEG logo or watermark shown faded behind the visible signature (needs rect or a visible field)." },
                    "graphic": {
                        "type": "object",
                        "description": "Exactly one of image, text or strokes.",
                        "properties": {
                            "image": { "type": "string", "description": "A PNG or JPEG file." },
                            "text": { "type": "string", "description": "Typed in the script font." },
                            "strokes": { "type": "array", "items": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } } },
                        },
                        "minProperties": 1,
                        "maxProperties": 1,
                    },
                    "appearance": {
                        "type": "object",
                        "description": "What a visible signature shows; items not given keep their default.",
                        "properties": {
                            "name": { "type": "boolean", "description": "Default true." },
                            "date": { "type": "boolean", "description": "Default true." },
                            "reason": { "type": "boolean", "description": "Default false." },
                            "location": { "type": "boolean", "description": "Default false." },
                            "distinguished_name": { "type": "boolean", "description": "Default false." },
                            "labels": { "type": "boolean", "description": "Default true." },
                        },
                        "additionalProperties": false,
                    },
                    "labels": {
                        "type": "object",
                        "description": "The words of a visible signature's labels (at most 200 characters each, Western European characters only); labels not given stay English.",
                        "properties": {
                            "signed_by": { "type": "string", "description": "Above the name. Default \"Digitally signed by\"." },
                            "distinguished_name": { "type": "string", "description": "Before the certificate's subject. Default \"DN: \"." },
                            "reason": { "type": "string", "description": "Default \"Reason: \"." },
                            "location": { "type": "string", "description": "Default \"Location: \"." },
                            "date": { "type": "string", "description": "Default \"Date: \"." },
                        },
                        "additionalProperties": false,
                    },
                    "out": { "type": "string", "description": "Where to save the signed document." },
                    "run_form_scripts": { "type": "boolean", "description": "Run a dynamic form's preSign and postSign scripts for the field (default false)." },
                }),
                &["doc", "id", "out"],
            )),
        t("sign_trust", "Trust certificates", "Add certificates (.cer/.crt/.pem/.der, a .p7b/.p7c bundle, or the certificates in a .p12 with `password`) to the trusted certificates used to validate signatures, or clear the list (clear: true). `eu_trusted_list` loads a trust list kept apart from them, off until asked for: the path of a file of CA certificates (DER one after the other, or PEM; the EU Trusted Lists' qualified CAs, say), whose CAs may vouch for signers but never for a time-stamp authority; false removes it. The changes of one call are applied together, or not at all if an argument is bad, and every open document is revalidated once. Returns the trusted list and the loaded trust lists.").with(schema(
            json!({ "paths": { "type": "array", "items": { "type": "string" } }, "password": { "type": "string" }, "clear": { "type": "boolean" }, "eu_trusted_list": { "type": ["string", "boolean"] } }),
            &[],
        )),
        t("comment_mark", "Mark a comment with a checkmark", "Mark or unmark a comment with a checkmark (Acrobat: Mark with checkmark), recorded as a private reply. Undoable.").with(schema(
            comment_ref(json!({ "marked": { "type": "boolean", "description": "Default true." }, "author": { "type": "string" } })),
            &["doc"],
        )),
        t("comment_lock", "Lock a comment", "Lock or unlock a comment (Properties ▸ Locked). Locked comments can't be moved, resized, restyled or deleted; their text stays editable. Undoable.").with(schema(
            comment_ref(json!({ "locked": { "type": "boolean", "description": "Default true." } })),
            &["doc"],
        )),
        t("layer_set", "Show or hide a layer", "Show or hide a layer (optional content group), as the Layers panel's eye icon does. layer is its name as doc_info lists it (every layer with that name) or its 1-based position in that list. A view setting: page_render draws with it, and the file doesn't change. Returns every layer with its visibility.")
            .with(schema(
                json!({ "doc": doc(), "layer": { "type": ["string", "integer"], "description": "A layer name, or a 1-based position in doc_info's layers." }, "visible": { "type": "boolean" } }),
                &["doc", "layer", "visible"],
            )),
        t("comments_hide", "Hide all comments", "Hide or show every comment on the page (fields and links still draw). With types, hide or show only the comments of those types (the viewer's Show comment types menu) and leave Hide all comments as it is; the result lists the types now hidden. A view setting: the file doesn't change.")
            .cmd("comment.hide_all")
            .with(schema(
                json!({
                    "doc": doc(),
                    "hidden": { "type": "boolean", "description": "Default true. With types: true hides them, false shows them again." },
                    "types": {
                        "type": "array",
                        "items": { "type": "string", "enum": pdfcraft_engine::COMMENT_TYPES },
                        "description": "Annotation subtypes to hide or show, such as Highlight or FreeText (case does not matter). An empty list with hidden false shows every type."
                    }
                }),
                &["doc"],
            )),
        t("view_reading_colors", "Set reading colours", "Set the document's reading colours (Acrobat's Replace Document Colors, in the Reading Options): solid text and line-art paints are remapped for readability and the page clears to the background colour in page_render. A view setting: the file doesn't change. mode is one of: off, black-on-white, white-on-black, yellow-on-black, green-on-black, or custom (which takes text and background as #RRGGBB). only_black maps only near-black paints (default false) and line_art also maps line-art paints (default true); both override the mode's preset. A flag that differs from the mode's preset default makes the returned mode read custom, because the resulting params no longer match any preset. Returns the resulting setting.")
            .cmd("a11y.reading_options")
            .with(schema(
                json!({
                    "doc": doc(),
                    "mode": { "type": "string", "enum": ["off", "black-on-white", "white-on-black", "yellow-on-black", "green-on-black", "custom"] },
                    "text": { "type": "string", "description": "With mode custom: the text colour, #RRGGBB." },
                    "background": { "type": "string", "description": "With mode custom: the background colour, #RRGGBB." },
                    "only_black": { "type": "boolean", "description": "Map only near-black paints. Default false." },
                    "line_art": { "type": "boolean", "description": "Also map line-art paints. Default true." },
                }),
                &["doc", "mode"],
            )),
        t("comments_summarize", "Summarize comments", "Make a PDF summarising every comment (number, author, type, date, text, replies), sorted by page, author, date or type.")
            .cmd("comment.summarize")
            .with(schema(
                json!({ "doc": doc(), "sort": { "type": "string", "enum": ["page", "author", "date", "type"] }, "out": save_out, "open": open }),
                &["doc"],
            )),
        t("comment_edit", "Edit a comment", "Change a comment's text, colour, opacity (the whole comment's, or its fill's and text's own), line width, font size (text box/typewriter/callout), fill (rectangle/oval/polygon/text box/callout; \"none\" removes it), border colour (`border_color`, text box/typewriter/callout; \"text\" gives it the text's colour again), bold, italic and underlined parts of a text box's text (`text_runs`; comment_list gives them), rectangle (rectangle/oval/text box/stamp, or a callout's text box: its arrow point stays and its leader line re-attaches), position (`move` [dx, dy] in points) or shape (`points`: a line's two ends, the corners of connected lines, a polygon or a cloud, or a callout's arrow point and knee, as comment_list gives them), or, for a highlight, underline, strikethrough or squiggly underline, the text it marks (`find`: text on the page, the first match or every match with `all`; or `quads`), which extends or reduces it and keeps its colour and replies. Stamps keep their original appearance when resized. One undo step.").with(schema(
            comment_ref(json!({
                "contents": { "type": "string" },
                "color": color(),
                "opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The whole comment's opacity: its fill and text drop opacities of their own." },
                "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The fill's own opacity (rectangle, oval, polygon, cloud, text box, typewriter text, callout); the line or border keeps the comment's." },
                "text_opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "The text's own opacity (text box, typewriter text, callout)." },
                "width": { "type": "number", "minimum": 0 },
                "fill": { "type": "string", "description": "Interior colour of a rectangle, oval, polygon, text box or callout: #RRGGBB, a colour name, or \"none\" for no fill." },
                "border_color": { "type": "string", "description": "A text box's, typewriter text's or callout's border colour: #RRGGBB, a colour name, or \"text\" for the text's colour." },
                "border_shape": { "type": "string", "enum": ["rectangle", "oval", "circle"], "description": "A text box's or typewriter text's border shape: an oval or a circle goes around the text, which keeps its place." },
                "font_size": { "type": "number", "minimum": 1, "maximum": 400, "description": "Font size in points of a text box, typewriter text or callout; the box grows to hold the text." },
                "text_runs": { "type": "array", "items": { "type": "object", "properties": { "start": { "type": "integer", "minimum": 0 }, "end": { "type": "integer", "minimum": 1 }, "bold": { "type": "boolean" }, "italic": { "type": "boolean" }, "underline": { "type": "boolean" } }, "required": ["start", "end"], "additionalProperties": false }, "description": "The bold, italic and underlined parts of a text box's text, replacing those it has ([] makes it plain): character positions in the text, a line break counting as one, end excluded. New contents drop them." },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                "move": point(),
                "points": { "type": "array", "items": point(), "minItems": 1, "description": "A line's two ends, every corner of connected lines, a polygon or a cloud, or a callout's arrow point and (optionally) knee, in page coordinates. A callout given its arrow point alone keeps the knee it has." },
                "find": { "type": "string", "description": "Highlight, underline, strikethrough or squiggly underline only: the text on the page (case-insensitive) it now marks, in place of what it marked." },
                "all": { "type": "boolean", "description": "With `find`: mark every match on the page, not just the first." },
                "quads": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 8, "maxItems": 8 }, "description": "Highlight, underline, strikethrough or squiggly underline only: the text area it now marks, a quadrilateral per line, in page coordinates." },
            })),
            &["doc"],
        )),
        t("comment_image_preview", "Preview image signature layers", "Return a PNG of the page without the selected image signature/initials (layer=background, default), or its embedded image with alpha (layer=image; refused when the document's security doesn't allow copying). Includes the displayed rectangle, document rotation, image_rotation (how far clockwise the image is shown turned) and annotation opacity. Cache these layers for live placement/resizing; commit once with comment_edit. Does not change the document or undo history.")
            .ro().with(schema(comment_ref(json!({ "layer": { "type": "string", "enum": ["background", "image"], "default": "background" }, "dpi": { "type": "number", "minimum": 1, "maximum": 600, "default": 96 } })), &["doc"])),
        t("comment_delete", "Delete a comment", "Delete a comment with its pop-up and replies, or one reply (its id, or page and index, from comment_list) with its pop-up and the replies to it; the comment and its other replies stay. Undoable.").destructive().with(schema(comment_ref(json!({})), &["doc"])),
        t("comment_popup", "Open, close or move a comment's pop-up", "Open or close a comment's pop-up window (open), or move it (rect, in page view coordinates as comment_list reports). A comment without a pop-up gets one beside it. Text boxes, Fill & Sign marks and replies have none of their own. Undoable.")
            .with(schema(comment_ref(json!({
                "open": { "type": "boolean" },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
            })), &["doc"])),
        t(
            "comments_copy",
            "Copy comments",
            "The XFDF of these comments, each with its replies: what Copy puts on the clipboard. Paste it into this or another document with comments_paste. `comments`: [[page, index], …], 1-based as comment_list reports them.",
        )
        .ro()
        .with(schema(
            json!({
                "doc": doc(),
                "comments": { "type": "array", "items": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2 }, "minItems": 1 }
            }),
            &["doc", "comments"],
        )),
        t(
            "comments_paste",
            "Paste comments",
            "Add the comments of an XFDF text (from comments_copy) to `page` as new comments: copies under names of their own, so nothing in the document is replaced and pasting twice gives two sets; replies keep their copied parent. `at` [x, y] (points, origin at the top-left of the displayed page, y down, as comment_add takes them) puts the centre of the copies' bounding box there; without it they keep their positions. Undoable.",
        )
        .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "xfdf": { "type": "string" }, "at": point() }), &["doc", "page", "xfdf"])),
        t(
            "doc_protect",
            "Protect with passwords",
            "Encrypt the document (applied by the next doc_save, a full rewrite). open_password is needed to open it. permissions_password is needed to change security and lifts the restrictions given by printing/changes/copy/accessibility; those restrictions (and their defaults) apply only when permissions_password is given. With open_password alone the document is encrypted and everything stays allowed, so passing a restriction without permissions_password is an error. Passwords are never echoed back. Undoable.",
        )
        .cmd("protect.password")
        .with(schema(
            json!({
                "doc": doc(),
                "open_password": { "type": "string", "minLength": 1, "description": "Required to open the document. On its own it restricts nothing." },
                "permissions_password": { "type": "string", "minLength": 1, "description": "Required to change security; enables printing/changes/copy/accessibility and their defaults." },
                "printing": { "type": "string", "enum": ["none", "low", "high"], "description": "Needs permissions_password. Default high." },
                "changes": { "type": "string", "enum": ["none", "pages", "fill-sign", "comment-fill-sign", "any-except-extract"], "description": "Needs permissions_password. Default none." },
                "copy": { "type": "boolean", "description": "Allow copying text and images (needs permissions_password; default false)." },
                "accessibility": { "type": "boolean", "description": "Allow screen readers to read the text (needs permissions_password; default true)." },
                "compatibility": { "type": "string", "enum": ["aes-256", "aes-128", "rc4-128", "rc4-40"], "description": "Default aes-256 (Acrobat X and later)." },
                "encrypt_metadata": { "type": "boolean", "description": "Default true." },
            }),
            &["doc"],
        )),
        t("security_policy_list", "List security policies", "The saved password-protection settings of this tool session (security_policy_save). A policy never holds a password. The app's own saved policies are not shared with the tools.")
            .ro()
            .cmd("protect.password")
            .with(schema(json!({}), &[])),
        t("security_policy_save", "Save a security policy", "Keep password-protection settings under a name, for this tool session; a policy of the same name is replaced. No password is stored. password_for viewing: the password opens the document; editing: it changes the restrictions (printing, changes, copy, accessibility apply only then).")
            .cmd("protect.password")
            .with(schema(
                json!({
                    "name": { "type": "string", "minLength": 1, "maxLength": 80 },
                    "password_for": { "type": "string", "enum": ["viewing", "editing"] },
                    "printing": { "type": "string", "enum": ["none", "low", "high"] },
                    "changes": { "type": "string", "enum": ["none", "pages", "fill-sign", "comment-fill-sign", "any-except-extract"] },
                    "copy": { "type": "boolean" }, "accessibility": { "type": "boolean" },
                    "compatibility": { "type": "string", "enum": ["aes-256", "aes-128", "rc4-128", "rc4-40"] },
                    "encrypt_metadata": { "type": "boolean" },
                }),
                &["name", "password_for"],
            )),
        t("security_policy_delete", "Delete a security policy", "Forget a saved security policy.")
            .destructive()
            .cmd("protect.password")
            .with(schema(json!({ "name": { "type": "string", "minLength": 1 } }), &["name"])),
        t("doc_protect_with_policy", "Protect with a security policy", "Encrypt the document with a saved policy's settings and the password given (applied by the next doc_save). Undoable.")
            .cmd("protect.password")
            .with(schema(
                json!({ "doc": doc(), "policy": { "type": "string", "minLength": 1 }, "password": { "type": "string", "minLength": 1 } }),
                &["doc", "policy", "password"],
            )),
        t("doc_unprotect", "Remove security", "Remove password security (the document must have been opened with its permissions password, or have none). Applied by the next doc_save. Undoable.")
            .cmd("protect.remove")
            .destructive()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("page_replace", "Replace pages", "Replace the content of pages with pages of another PDF (same count). Links, comments, form fields and bookmarks on the original pages stay, as in Acrobat. Undoable.")
            .cmd("page.replace")
            .with(schema(json!({ "doc": doc(), "pages": pages("to replace"), "path": path_arg(), "from_pages": pages("of the other file, in order (default: its first pages)") }), &["doc", "pages", "path"])),
        t("page_duplicate", "Duplicate pages", "Insert copies of pages so the first copy becomes page `at`, or after the last of them when `at` is left out (fonts and images are shared, not copied). Undoable.")
            .cmd("page.duplicate")
            .with(schema(json!({ "doc": doc(), "pages": pages("to duplicate"), "at": { "type": "integer", "minimum": 1 } }), &["doc", "pages"])),
        t("page_templates", "List page templates", "The document's page templates (ISO 32000-2 §7.7.4: the name dictionary's /Templates, pages kept out of the document, then /Pages, named visible pages): each name, and whether it is hidden. A form's JavaScript adds pages from them (Template.spawn) or shows them (Template.hidden = false).")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("page_template_spawn", "Add a page from a template", "Insert a copy of page template `name` so it becomes page `at` (default: after the last page), as JavaScript's Template.spawn does. With rename (the default, as in Acrobat) the copy's fields are its own, named P<at-1>.<name>.<field>; with rename false they are more widgets of the template's fields and share their values. Undoable.")
            .with(schema(json!({ "doc": doc(), "name": { "type": "string" }, "at": { "type": "integer", "minimum": 1 }, "rename": { "type": "boolean" } }), &["doc", "name"])),
        t("page_template_set_hidden", "Show or hide a page template", "Show page template `name` (hidden false: its own page goes at the end of the document, with its fields) or hide it again (hidden true: the page leaves the document and is kept as a template), as JavaScript's Template.hidden does. Undoable.")
            .with(schema(json!({ "doc": doc(), "name": { "type": "string" }, "hidden": { "type": "boolean" } }), &["doc", "name", "hidden"])),
        t(
            "page_transition_set",
            "Set page transitions",
            "Set or remove the transition and display time pages play in a full-screen presentation (ISO 32000-2 §12.4.4; Acrobat's Organize ▸ Page Transitions). style: Split, Blinds, Box, Wipe, Dissolve, Glitter, R (replace, no effect), Fly, Push, Cover, Uncover or Fade, or none to remove the transition; duration in seconds (default 1); dimension horizontal/vertical (Split, Blinds); motion inward/outward (Split, Box, Fly); direction 0, 90, 180, 270, 315 or none (Wipe, Glitter, Fly, Cover, Uncover, Push); scale and opaque for Fly. display: seconds the page stays before advancing; left out, the page waits for the presenter. doc_info lists the result under transitions.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to change (default: all)"),
                "style": { "type": "string", "enum": ["none", "Split", "Blinds", "Box", "Wipe", "Dissolve", "Glitter", "R", "Fly", "Push", "Cover", "Uncover", "Fade"] },
                "duration": { "type": "number", "minimum": 0 },
                "dimension": { "type": "string", "enum": ["horizontal", "vertical"] },
                "motion": { "type": "string", "enum": ["inward", "outward"] },
                "direction": { "description": "0, 90, 180, 270, 315 or \"none\"" },
                "scale": { "type": "number", "exclusiveMinimum": 0 },
                "opaque": { "type": "boolean" },
                "display": { "type": "number", "minimum": 0 },
            }),
            &["doc"],
        )),
        t(
            "page_set_box",
            "Set page boxes / crop",
            "Set a page box (crop by default; also trim, bleed, art, media) on pages: either margins from the media box [left, bottom, right, top] in default user-space units of the unrotated page (not points when the page has /UserUnit), or an absolute rect in points from the top-left of the displayed page. Omit both to reset the box to its default. Undoable.",
        )
        .cmd("page.boxes")
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to change (default: all)"),
                "box": { "type": "string", "enum": ["crop", "trim", "bleed", "art", "media"] },
                "margins": { "type": "array", "items": { "type": "number", "minimum": 0 }, "minItems": 4, "maxItems": 4 },
                "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
            }),
            &["doc"],
        )),
        t(
            "page_remove_white_margins",
            "Remove white margins",
            "Crop pages to their content, as Crop Pages ▸ Remove White Margins does: each page's crop box becomes the bounds of everything the page paints (text, images, drawings, visible annotations), found from a raster of the page at up to 144 dpi (so to about half a point; coarser on very large pages) where a pixel counts as content unless it is transparent or nearly white (every colour channel 250 or more), plus `padding` points on every side (default 0), never beyond the current crop box. /Rotate and /UserUnit are followed. The page is judged as the file sets it, whatever the view shows: layers are at the file's own defaults and comments are shown. The box is rounded outward to 0.01 pt and is at least 1 user unit on a side. A page with no content is left as it is and listed in `blank`; a page whose content already fills its crop box is listed in `unchanged`; a page that couldn't be drawn is left as it is and listed in `failed` with why. `cropped` lists the new crop box of each page in user space [x0, y0, x1, y1]. It sets the same crop box page_set_box does, so the media box is untouched, and all pages go in one undoable step. No per-odd/even or per-page-size options; whiteness is judged from the drawn page, not from the page's content stream.",
        )
        .cmd("page.remove_white_margins")
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to crop (default: all)"),
                "padding": { "type": "number", "minimum": 0, "maximum": pdfcraft_engine::white_margins::MAX_PADDING, "description": "Points of white to keep around the content on every side (default 0)." },
            }),
            &["doc"],
        )),
        t(
            "page_scale",
            "Scale pages to a size",
            "Scale page contents to a new page size in points: fit (default) shrinks or enlarges the visible page to fit inside the size, centred; fill covers the size, and what overflows is clipped from view but stays in the PDF: it is not deleted or redacted. orientation match (default) turns the size to the page's own orientation as displayed; exact uses it as given. Comments, links, destinations and measuring scales move with the content; geospatial measures are left as they were, and what the scaling left so is listed in the result's repairs. Limits, also listed in the result's notes: content that pops more graphics states than it pushes can escape the scaling, and thumbnails are not rescaled. Undoable.",
        )
        .cmd("page.scale")
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to scale (default: all)"),
                "width": { "type": "number", "minimum": 1 },
                "height": { "type": "number", "minimum": 1 },
                "mode": { "type": "string", "enum": ["fit", "fill"] },
                "orientation": { "type": "string", "enum": ["match", "exact"] },
                "shared_measures": {
                    "description": "What scaled pages use for a measuring scale that pages left as they are also use: \"split\" (default) gives them a rescaled copy of their own; a list of { measure, use } object references, each a match page_scale_shared_measures lists, points them at that existing scale instead. A use is checked as the list checks its matches, so one that reads as the rescaled copy is taken even when the list stopped before it (matches_complete false); one that does not is refused, with nothing changed.",
                    "oneOf": [
                        { "type": "string", "enum": ["split"] },
                        { "type": "array", "items": { "type": "object", "properties": { "measure": obj_ref(), "use": obj_ref() }, "required": ["measure", "use"], "additionalProperties": false } }
                    ]
                },
            }),
            &["doc", "width", "height"],
        )),
        t(
            "page_scale_shared_measures",
            "List measuring scales a scaling would share",
            "Before page_scale: the measuring scales (rectilinear /Measure dictionaries) that scaling these pages to this size would rescale on some pages while pages left as they are keep using them. Each lists its object reference, ratio, the pages scaled, the pages kept (1-based; the first 20, with kept_count giving them all), the scale factor (null when the pages are scaled by different amounts) and matches: other scales in the document, used by pages left as they are, that read as the rescaled copy to within rounding (same units, origin and number formats, every other factor equal, and the first factor close enough that a length up to 1000 user-space units, and an area up to its square, moves by at most half the step its coordinate, distance and area formats show, so a reading on a rounding boundary can show one step apart; at most 32 per scale, each with its first 20 pages and page_count; matches_complete is false when the search stopped early, at 32 or at its comparison budget, and a scale not listed may then still match). Pages, a size or measuring scales page_scale would refuse are refused here too; the document's security is not checked here (page_scale needs permission to change both the document and its comments). Pass a match to page_scale's shared_measures to reuse it; references hold until the document is next edited or saved. Read-only.",
        )
        .ro()
        .cmd("page.scale")
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to scale (default: all)"),
                "width": { "type": "number", "minimum": 1 },
                "height": { "type": "number", "minimum": 1 },
                "mode": { "type": "string", "enum": ["fit", "fill"] },
                "orientation": { "type": "string", "enum": ["match", "exact"] },
            }),
            &["doc", "width", "height"],
        )),
        t(
            "doc_header_footer",
            "Add header and footer",
            "Add a header and/or footer to pages. Text boxes: header_left/center/right, footer_left/center/right. Tokens: <<1>> page number, <<n>> page count, <<1 of n>>, <<Page 1 of n>>, <<1/n>>, dates <<m/d/yyyy>> <<yyyy-mm-dd>> <<mmmm d, yyyy>> <<dd.mm.yyyy>> (and more), Bates <<Bates Number#6#1#PREFIX#SUFFIX>>. shrink: true scales the page content down evenly into the room the header and footer leave free, so they don't cover it. font: Helvetica (default), Times or Courier; Thai is drawn from PdfCraft's built-in Thai face beside it (a build without one refuses it). replace: true swaps out every one on those pages. update: an id from doc_header_footers changes that one alone, on its own pages unless pages is given; settings left out go back to their defaults, and the result lists them again (the changed one under a new id). Undoable.",
        )
        .cmd("edit.header_footer")
        .with(schema(
            json!({
                "doc": doc(),
                "pages": pages("to mark (default: all)"),
                "update": { "type": "string", "minLength": 1, "description": "The id doc_header_footers lists for the header and footer to change; refused once that one has been changed or removed. Not with replace." },
                "header_left": { "type": "string" }, "header_center": { "type": "string" }, "header_right": { "type": "string" },
                "footer_left": { "type": "string" }, "footer_center": { "type": "string" }, "footer_right": { "type": "string" },
                "font": { "type": "string", "enum": ["Helvetica", "Times", "Courier"] },
                "font_size": { "type": "number", "exclusiveMinimum": 0 },
                "color": { "type": "string", "description": "#RRGGBB or a colour name." },
                "margins": { "type": "array", "items": { "type": "number", "minimum": 0 }, "minItems": 4, "maxItems": 4, "description": "Top, bottom, left, right in points (default 36, 36, 72, 72)." },
                "start_number": { "type": "integer", "minimum": 1 },
                "shrink": { "type": "boolean", "description": "Shrink the page content so the header and footer don't cover it (default false)." },
                "replace": { "type": "boolean" },
            }),
            &["doc"],
        )),
        t("doc_watermark", "Add watermark", "Add a watermark to pages: text, or a picture from `file` (an image, or page `file_page` of a PDF) at `scale` of the page (default 0.5); rotated (degrees counter-clockwise, default 45), semi-transparent (opacity 0–1, default 0.5), text fitted to the page unless font_size is given (Thai drawn from PdfCraft's built-in Thai face; a build without one refuses it), on top unless behind: true; moved from the page centre by `offset_x` (right) and `offset_y` (up) points (default 0), or placed from an edge: with `from_x` left or right, or `from_y` top or bottom, that offset is the distance inward from the edge to the watermark's own edge. replace: true swaps out existing ones. Undoable.")
            .cmd("edit.watermark")
            .with(schema(
                json!({
                    "doc": doc(),
                    "pages": pages("to mark (default: all)"),
                    "text": { "type": "string", "minLength": 1 },
                    "file": { "type": "string" },
                    "file_page": { "type": "integer", "minimum": 1 },
                    "scale": { "type": "number", "exclusiveMinimum": 0, "maximum": 1 },
                    "font_size": { "type": "number", "exclusiveMinimum": 0 },
                    "color": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "rotation": { "type": "number" },
                    "behind": { "type": "boolean" },
                    "from_x": { "type": "string", "enum": ["left", "center", "right"] },
                    "from_y": { "type": "string", "enum": ["top", "center", "bottom"] },
                    "offset_x": { "type": "number", "description": "Points right of the page centre (negative: left), or inward from the from_x edge." },
                    "offset_y": { "type": "number", "description": "Points above the page centre (negative: below), or inward from the from_y edge." },
                    "replace": { "type": "boolean" },
                }),
                &["doc"],
            )),
        t("doc_background", "Add background", "Fill page backgrounds with a colour, or a picture from `file` (an image, or page `file_page` of a PDF) fitted at `scale` (default 1), behind the content. A page that paints its own opaque white backdrop would hide it, so that backdrop is replaced unless replace_backdrop is false (removing the background turns it back on where that is still safe, and doc_remove_marks warns about the pages where it isn't); a scanned page's picture still hides it (doc_backdrops lists both). Undoable.")
            .cmd("edit.background")
            .with(schema(
                json!({ "doc": doc(), "pages": pages("to fill (default: all)"), "color": { "type": "string" }, "file": { "type": "string" }, "file_page": { "type": "integer", "minimum": 1 }, "scale": { "type": "number", "exclusiveMinimum": 0, "maximum": 1 }, "opacity": { "type": "number", "minimum": 0, "maximum": 1 }, "replace": { "type": "boolean" }, "replace_backdrop": { "type": "boolean", "description": "Replace a white backdrop the page paints itself, which would hide the background. Default true." } }),
                &["doc"],
            )),
        t("doc_printer_marks", "Add printer marks", "Print production: trim marks, bleed marks (dashed, at the bleed box), registration targets, colour bars and a page-information line (label, page n of N, date) drawn outside the trim box as a removable page mark, in registration colour (Separation All, so on every plate) except the process-ink colour bars; the page is widened by make_room points a side when the marks would fall outside it (the trim box stays). replace (default true) replaces marks added before. Undoable; doc_remove_marks kind printer_marks takes them off.")
            .cmd("prepress.marks")
            .with(schema(
                json!({
                    "doc": doc(), "pages": pages("the pages to mark (default all)"),
                    "trim": { "type": "boolean" }, "bleed": { "type": "boolean" }, "registration": { "type": "boolean" }, "color_bars": { "type": "boolean" }, "page_info": { "type": "boolean" },
                    "line_weight": { "type": "number", "minimum": 0.1, "maximum": 4, "description": "Points (Acrobat offers 0.25, 0.5 and 1)." },
                    "make_room": { "type": "number", "maximum": 288, "description": "Points to widen the page by on each side when needed (default 36); negative leaves the page as it is." },
                    "label": { "type": "string", "description": "The page-information line's label (default: the file's name)." },
                    "date": { "type": "string", "description": "The page-information line's date (default: today)." },
                    "replace": { "type": "boolean" },
                }),
                &["doc"],
            )),
        t("doc_backdrops", "List page backdrops", "Pages that paint their own backdrop, which hides a background added behind the content: `fill` (an opaque white fill doc_background can replace) or `image` (a page-sized picture, e.g. a scan, that still hides it). Pages are 1-based; pages without one are left out.")
            .ro()
            .cmd("edit.background")
            .with(schema(json!({ "doc": doc(), "pages": pages("to check (default: all)") }), &["doc"])),
        // No command: edit.header_footer.update changes the document, and this only lists.
        t("doc_header_footers", "List headers and footers", "The headers and footers in the document, each with an `id` for doc_header_footer's `update`, its 1-based `pages` and the `text` of its boxes, tokens unexpanded (left out, with `text_withheld`, when the document does not allow copying). Lists those PdfCraft recorded settings for, in page order; older ones and other tools' are left out. An id names its header and footer wherever it moves and whatever else changes, until that one is changed or removed (or PdfCraft restarts); an update with it after that is refused, even once one with the same settings is added again (that one gets a new id).")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_remove_marks", "Remove header & footer, Bates numbering, watermark, background or printer marks", "Remove every header and footer, watermark, background or printer marks PdfCraft (or a compatible tool) added. kind bates removes only the headers and footers marked as drawing Bates numbers (doc_header_footer with a Bates token, doc_bates_multi), leaving other headers and footers, but it takes the shrink the Bates numbers made room for, so a header kept from the same call can sit over full-size content, and a box holding both text and a Bates token goes whole; Bates numbers without that marker stay. kind header_footer also removes Bates numbers PdfCraft added (use doc_bates_remove to remove only those). Kind header_footer removes the ones PdfCraft (or a compatible tool) added as headers and footers before it marked them; Bates numbers drawn as ordinary page content (by other tools) stay under every kind. Undoable.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "kind": { "type": "string", "enum": ["header_footer", "bates", "watermark", "background", "printer_marks"] } }), &["doc", "kind"])),
        t("doc_bates_remove", "Remove Bates numbering", "Remove the Bates numbers PdfCraft added to this document (doc_header_footer with a <<Bates Number…>> token). Only Bates numbers go (when a header or footer box mixes a Bates token with other text on one line, only the token goes): ordinary headers and footers, watermarks, backgrounds and page content stay. Bates numbers added by PdfCraft before they were kept apart, and numbers added by other tools, are not recognised. `pages` limits the removal to those pages (default: every page); a page's shrink is restored only on pages where no header or footer still needs it. Fails when the document, or the chosen pages, have no Bates numbers to remove, and when `pages` is empty or names a page the document does not have. Undoable.")
            .destructive()
            .cmd("edit.bates_remove")
            .with(schema(json!({ "doc": doc(), "pages": pages("to remove Bates numbers from (default: all)") }), &["doc"])),
        t("doc_export_images", "Export pages as images", "Write pages as PNG, JPEG or TIFF files (`<name>_page_<n>.png|jpg|tif`) into a folder, at a resolution (default 150 dpi). JPEG and TIFF are flattened onto white paper. A page too large for the renderer at that resolution is drawn at the most it allows, listed in `lower_dpi` ({page, dpi}). Includes unsaved edits. The folder is made only after format and dpi are accepted. A file already there with one of the names is never replaced: the call is refused, naming it, and nothing is written. If a page cannot be drawn or a page file cannot be written, the files this call wrote are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\"). Another process writing to the folder meanwhile is not guarded against.")
            .cmd("export.image")
            .with(schema(
                json!({
                    "doc": doc(),
                    "folder": { "type": "string" },
                    "format": { "type": "string", "enum": ["png", "jpeg", "tiff"] },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100, "description": "JPEG quality (default 85)." },
                    "dpi": { "type": "number", "minimum": 18, "maximum": 1200 },
                    "pages": pages("to export (default: all)"),
                }),
                &["doc", "folder"],
            )),
        t("accessibility_autotag_preview", "Preview automatic tags", "Propose paragraph and heading tags for visible text blocks on one page. Returns page bounds, tentative roles and reasons. Does not change the PDF or claim accessibility compliance. Images, tables, lists, annotations and existing structure require separate review.")
            .ro()
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 } }), &["doc", "page"])),
        t("accessibility_autotag_apply", "Automatically tag text-only PDF", "Write marked content, a Document structure element, heading and paragraph tags and a parent tree for every text object in an untagged, text-only PDF. Text repeating at the top or bottom of most pages (running headers, footers and page numbers) is marked as pagination artifacts instead and listed in running_text. Refuses graphics, images, annotations, forms, existing tags and malformed streams before changing anything. Review all resulting roles; this does not certify accessibility. Undoable.")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("accessibility_autotag_form_fields", "Tag form fields", "Write `/Form` tags, widget structure-parent keys, and a parent tree for all page widgets in an untagged AcroForm. An existing tree is extended when its root is one Document element and its parent tree is a Nums array or a bounded Kids tree; other layouts are refused for review. Text, figures, links, and other content are not tagged.")
            .cmd("a11y.autotag_fields")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("accessibility_check", "Check for accessibility", "Run the Accessibility Checker's full check (32 rules in 7 categories: document, page_content, forms, alternate_text, tables, lists, headings). Each rule is passed, failed (with findings and pages), manual (needs a person) or skipped. Findings on locatable figures, annotations and form widgets include bbox_user_space in PDF coordinates. Colour contrast is off unless all is true; rules (ids such as tagged-pdf, figures-alt-text) or categories narrow the check; pages limit the page rules.")
            .ro()
            .cmd("a11y.check")
            .with(schema(
                json!({
                    "doc": doc(),
                    "rules": { "type": "array", "items": { "type": "string" } },
                    "categories": { "type": "array", "items": { "type": "string", "enum": ["document", "page_content", "forms", "alternate_text", "tables", "lists", "headings"] } },
                    "all": { "type": "boolean", "description": "Include rules that are off by default (colour contrast)." },
                    "pages": pages("for the page rules (default: all)"),
                }),
                &["doc"],
            )),
        t("accessibility_find_untagged", "Find untagged content", "Find untagged painted page content, annotations, and form widgets. This focused check does not modify the PDF or claim that its other accessibility rules pass.")
            .ro()
            .cmd("a11y.find_untagged")
            .with(schema(json!({ "doc": doc(), "pages": pages("to search (default: all)") }), &["doc"])),
        t("accessibility_report", "Accessibility report", "Run the full check and write the accessibility report (HTML) to path; returns the results too. Takes the same options as accessibility_check.")
            .destructive()
            .cmd("a11y.report")
            .with(schema(
                json!({
                    "doc": doc(),
                    "path": { "type": "string" },
                    "rules": { "type": "array", "items": { "type": "string" } },
                    "categories": { "type": "array", "items": { "type": "string" } },
                    "all": { "type": "boolean" },
                    "pages": pages("for the page rules (default: all)"),
                }),
                &["doc", "path"],
            )),
        t("accessibility_review_record", "Accessibility review record", "Compare the same accessibility rules on two open versions of a PDF and write a JSON record to path. Includes document SHA-256 hashes, before/after rule statuses and finding counts, changed rules, and rules still needing review. Does not change either PDF or claim accessibility compliance. Open the original and edited copies as separate documents.")
            .destructive()
            .with(schema(
                json!({
                    "before": doc(),
                    "after": doc(),
                    "path": { "type": "string" },
                    "all": { "type": "boolean", "description": "Include rules that are off by default (colour contrast)." },
                }),
                &["before", "after", "path"],
            )),
        t("accessibility_review_save", "Save accessibility review decisions", "Write a local JSON sidecar for an open PDF with rule-level human review decisions. The sidecar records the PDF SHA-256; replacing one tied to different bytes requires replace: true. Does not change the PDF or assert compliance.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" }, "decisions": { "type": "array", "items": { "type": "object", "properties": { "rule": { "type": "string" }, "decision": { "type": "string", "enum": ["accepted", "needs_work", "skipped"] }, "page": { "type": "integer", "minimum": 1 }, "note": { "type": "string" } }, "required": ["rule", "decision"], "additionalProperties": false } }, "replace": { "type": "boolean" } }), &["doc", "path", "decisions"])),
        t("accessibility_review_load", "Open accessibility review decisions", "Read a local review sidecar only when its recorded SHA-256 matches the open PDF. Returns the decisions without changing the PDF.")
            .ro()
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" } }), &["doc", "path"])),
        t("accessibility_review_html", "Accessibility review summary", "Compare two open versions of a PDF and write a self-contained HTML summary of the same evidence as accessibility_review_record: document hashes, outcome counts, rule changes, and rules still requiring review. Does not change either PDF or claim accessibility compliance.")
            .destructive()
            .with(schema(
                json!({
                    "before": doc(),
                    "after": doc(),
                    "path": { "type": "string" },
                    "all": { "type": "boolean", "description": "Include rules that are off by default (colour contrast)." },
                }),
                &["before", "after", "path"],
            )),
        t("accessibility_fix", "Fix an accessibility problem", "Apply the checker's automatic fix for a rule: primary-language (value: the language, e.g. en-US), title (value: the title; default the current title or file name; also shows it in the title bar) or tab-order (every page tabs in structure order). Returns the rule's new status. Undoable.")
            .with(schema(json!({ "doc": doc(), "rule": { "type": "string", "enum": ["primary-language", "title", "tab-order"] }, "value": { "type": "string" } }), &["doc", "rule"])),
        t("accessibility_make_accessible", "Make accessible (safe fixes)", "Apply, as one undoable step, every safe automatic fix for a rule that currently fails: the document title (shown in the title bar), the document language when language is given (for example en-US) and structure tab order. Never writes tags, alternate text or tables and does not certify accessibility. Returns the rules fixed, the rules still failing, and rules left for manual review.")
            .cmd("a11y.make_accessible")
            .with(schema(json!({ "doc": doc(), "language": { "type": "string" } }), &["doc"])),
        t("accessibility_figures", "List figures", "The tagged figures (Figure elements, through the role map) in document order: figure number, page, alternate text and where the figure is drawn (top-left-origin points).")
            .ro()
            .cmd("a11y.alt_text")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("accessibility_set_alt", "Set alternate text", "Set a figure's alternate text (alt; empty or omitted clears it), or mark it decorative (decorative: true: its content becomes an artifact and the figure leaves the tags). Content a form XObject holds (a marked-content reference with /Stm) is changed in that form. Decorative actions reject annotation or object references, invalid content references (including a /Stm that names no form XObject), and tags with structure children before changing the document. figure is a number from accessibility_figures. Returns the figures. Undoable. For several figures in one undo step use accessibility_set_alts.")
            .cmd("a11y.alt_text")
            .with(schema(json!({ "doc": doc(), "figure": { "type": "integer", "minimum": 1 }, "alt": { "type": "string" }, "decorative": { "type": "boolean" } }), &["doc", "figure"])),
        t("accessibility_tags", "List structure tags", "List reachable indirect structure tags in document order with PDF object number, generation, nearest indirect parent, depth, page, type, title, actual text, alternate text, language, a table's summary and a header cell's scope, one page at a time: count is how many tags match, next the offset of the following page (null at the end). types, pages and max_depth keep only some tags. Inline tag dictionaries have no stable object reference and are not listed.")
            .ro()
            .cmd("a11y.tags")
            .with(schema(
                json!({
                    "doc": doc(),
                    "offset": { "type": "integer", "minimum": 0, "description": "Where the page starts, counted from 0 (the previous page's next)" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Tags in the page (default 200)" },
                    "types": { "type": "array", "items": { "type": "string" }, "description": "Only tags of these types, as listed in type (such as H1, H2, Table)" },
                    "pages": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "Only tags on these pages" },
                    "max_depth": { "type": "integer", "minimum": 0, "description": "Only tags at most this deep (0 = top level)" }
                }),
                &["doc"],
            )),
        t("accessibility_reading_order", "Read tagged reading order", "List the structure tree's content in logical reading order: each marked-content reference (and object reference, such as an annotation) with its owning element's type (as written and after the role map), depth, page, marked-content id, extracted text, and the alternate text, actual text and language of the element or its nearest ancestor with one. Includes inline (direct) elements that accessibility_tags cannot address. Read-only and bounded: each object is visited once, and truncated is true when limit or an internal limit stopped the walk.")
            .ro()
            .with(schema(json!({ "doc": doc(), "limit": { "type": "integer", "minimum": 1, "maximum": 10000, "description": "Most items to return (default 500)" } }), &["doc"])),
        t("accessibility_tag_content", "List tag content", "List the marked-content references directly owned by one reachable indirect structure tag, including page, MCID and extracted text. stream is the form XObject (object and generation) whose content holds the mark and numbers its MCIDs on its own, or null for the page's content. stream_unreadable is true when the mark's /Stm is not a reference or names no form XObject (such as another page's content stream), so the stream holding its content cannot be found: stream is then null and text empty.")
            .ro()
            .cmd("a11y.tags")
            .with(schema(json!({ "doc": doc(), "object": { "type": "integer", "minimum": 1 }, "generation": { "type": "integer", "minimum": 0, "maximum": 65535 } }), &["doc", "object", "generation"])),
        t("accessibility_set_tag_property", "Edit tag property", "Set or clear one property of a reachable indirect structure tag. Use object and generation from accessibility_tags. Properties: type, title, actual_text, alternate_text, language, summary (Table tags: the table's Summary attribute), scope (TH tags: Row, Column or Both). Summary and scope are written in the tag's Table attribute object (/A, /O /Table); the role map decides a tag's type. Empty or omitted value clears text properties, summary and scope; type requires a nonempty PDF name. Undoable.")
            .with(schema(json!({
                "doc": doc(), "object": { "type": "integer", "minimum": 1 },
                "generation": { "type": "integer", "minimum": 0, "maximum": 65535 },
                "property": { "type": "string", "enum": ["type", "title", "actual_text", "alternate_text", "language", "summary", "scope"] },
                "value": { "type": "string" },
            }), &["doc", "object", "generation", "property"])),
        t("accessibility_set_alts", "Set alternate text of several figures", "Set, clear or mark decorative the alternate text of several figures as one undo step (Set Alternate Text ▸ Save & Close; accessibility_set_alt does one figure per call and per undo step). `figures` is 1 to 100 items, each { figure, alt } (a figure number from accessibility_figures; alt a string of at most 4000 bytes, which is trimmed; an empty one clears the text) or { figure, decorative: true } (the figure's content becomes an artifact and the figure leaves the tags). Every item is checked before anything is changed: a figure named twice, an item with both alt and decorative or with neither, a value of the wrong type, an unknown key, or a number that is not a figure of the document refuses the whole call and writes nothing. A figure whose trimmed text already equals alt is reported in unchanged and left alone; a call that changes nothing makes no undo step. Returns changed (how many figures it edited) and set, cleared, decorative and unchanged (figure numbers). Use it to apply the suggestions of ai_alt_text_suggest that you accept.")
            .cmd("a11y.alt_text")
            .with(schema(json!({ "doc": doc(), "figures": { "type": "array", "minItems": 1, "maxItems": 100, "items": { "type": "object", "properties": { "figure": { "type": "integer", "minimum": 1 }, "alt": { "type": "string", "description": "At most 4000 UTF-8 bytes." }, "decorative": { "type": "boolean" } }, "required": ["figure"], "additionalProperties": false } } }), &["doc", "figures"])),
        t("accessibility_mark_tag_artifact", "Mark tag content as artifact", "Mark a reachable leaf structure tag's direct marked content as an artifact and remove the tag from the reading structure. Content a form XObject holds (a marked-content reference with /Stm) is changed in that form. Use object and generation from accessibility_tags. Annotation or object references, invalid content references, and structure children are rejected before changing the document. Tags with no direct marked content, content not found on its page or in its form, or content that a damaged or undecodable content stream may hide or change are also rejected. Undoable.")
            .with(schema(json!({
                "doc": doc(), "object": { "type": "integer", "minimum": 1 },
                "generation": { "type": "integer", "minimum": 0, "maximum": 65535 },
            }), &["doc", "object", "generation"])),
        t("accessibility_mark_untagged_artifact", "Mark untagged content as artifacts", "On each tagged page (one with /StructParents or content the structure tree claims), wrap painted content that is neither in claimed marked content nor an artifact in /Artifact marked content, so the page passes the tagged-content rule. This treats that content as decorative and hides it from assistive technology: tag anything that carries meaning instead. Pages without tags, or with damaged, unreadable or unpaired content, are skipped with a reason; marked content whose MCID the tree doesn't claim, forms holding MCID-marked content beside unmarked content, and paths built in one content stream and ended in the next are left and reported in notes. Images and forms with /StructParent are structure content and are never enclosed. Annotation appearances aren't touched and aren't reported. Only content streams that change are rewritten. One undo step. Returns the pages marked (1-based), the counts, the pages skipped, the notes and the document summary under document.")
            .with(schema(json!({ "doc": doc(), "pages": pages("to mark (default: all)") }), &["doc"])),
        t("accessibility_layout_table_to_blocks", "Change layout table to blocks", "Turn a table used only for layout (label and value pairs, a letterhead grid) into plain blocks in one step: the Table tag, its THead/TBody/TFoot and TR tags become Div, its TH, TD and Caption tags P (Div when they hold tags of their own). Content, reading order and the tags inside cells stay; a table nested in a cell stays a table; Table attributes (Summary, Scope, spans) are removed, other attributes kept. The tag's type must be Table after the role map; use object and generation from accessibility_tags. Undoable. Returns the tags as accessibility_tags does.")
            .with(schema(json!({
                "doc": doc(), "object": { "type": "integer", "minimum": 1 },
                "generation": { "type": "integer", "minimum": 0, "maximum": 65535 },
            }), &["doc", "object", "generation"])),
        t("accessibility_move_tag", "Move structure tag", "Move a reachable indirect structure tag before or after a direct sibling in their parent's /K array, changing tagged reading order without changing page appearance. Use object and generation values from accessibility_tags. Rejects distinct parents, duplicate references and positions that are already current. Undoable.")
            .with(schema(json!({
                "doc": doc(), "object": { "type": "integer", "minimum": 1 },
                "generation": { "type": "integer", "minimum": 0, "maximum": 65535 },
                "anchor": { "type": "integer", "minimum": 1 },
                "anchor_generation": { "type": "integer", "minimum": 0, "maximum": 65535 },
                "placement": { "type": "string", "enum": ["before", "after"] },
            }), &["doc", "object", "generation", "anchor", "anchor_generation", "placement"])),
        t("form_merge_data", "Merge data files into spreadsheet", "Collect the field values of form data files (FDF, XFDF) or filled-in PDF forms into one CSV file at path: a column per field name, a row per file. Returns the row and column counts (a field name that holds commas or line breaks is one column). Refused, and nothing written, when the table would hold more than 2,000,000 cells (columns times rows, empty ones included), which happens when many files each bring their own field names.")
            .cmd("form.merge_data")
            .with(schema(json!({ "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1 }, "path": { "type": "string" } }), &["paths", "path"])),
        t("js_run", "Run JavaScript", "Run Acrobat JavaScript in the document, as the JavaScript console does (or as push button `field`'s Mouse Up script when field is given; on a laid-out XFA form, `field` runs that button's XFA click script instead, JavaScript or FormCalc, which can add and remove rows and show or hide subforms). The form object model is available: this/getField, event, app, util, console, display, color, and the document-level scripts (except the PDF container scripts when XFA layout is active; they remain available through js_document_scripts). Field changes and resetForm are applied as one undoable step; returns the script's and subsequent field scripts' alerts (each with its message, title, icon and buttons, in order; popups, responses and message boxes take the ordered answers (on an XFA button only its message boxes do, xfa.host.messageBox, $host.messageBox and app.alert; its xfa.host.response and app.response return null and take none), each message box returning the button answered (1 OK, 2 Cancel, 3 No, 4 Yes); missing replies cancel input or give the message box's safe default: OK alone 1, Yes/No 3, otherwise 2), console output, requests (print, page, url, submit, attachment), error, and the errors of document-level scripts that failed (the rest still ran), plus warnings from applying the changes.")
            .cmd("tools.js_console")
            .with(schema(
                json!({ "doc": doc(), "script": { "type": "string" }, "field": { "type": "string", "description": "Run as this button's Mouse Up event." }, "field_id": {"type":"integer","minimum":0,"maximum":281474976710655u64,"description":"Optional exact field identity from form_fields; requires matching field name and is scoped to this document."}, "answers": {"type":"array","maxItems":32,"items":{"type":["string","null"],"maxLength":4096},"description":"Ordered popup, response and message box answers (every message box takes one, OK-only ones too; an XFA button's responses take none; \"1\" OK, \"2\" Cancel, \"3\" No, \"4\" Yes); strings are limited to 4096 UTF-8 bytes at runtime; null cancels a popup or response, and selects a message box's default (OK, Cancel or No, by button set)."} }),
                &["doc", "script"],
            )),
        t(
            "js_event",
            "Run a field's pointer or focus script",
            "Run the JavaScript action widget `widget` of AcroForm field `field` has for `event`, as when the pointer enters (mouse_enter), leaves (mouse_exit), presses (mouse_down) or releases (mouse_up) it, or it gains (on_focus) or loses (on_blur) the focus, in the document's script realm (variables document scripts and earlier scripts left are kept), with event.name Mouse Enter, Mouse Exit, Mouse Down, Mouse Up, Focus or Blur. Nothing runs when the widget has no JavaScript for that event, JavaScript is off, or the form is a laid-out XFA form (use form_focus and js_run there). What it changes is one undoable edit. Pointer-over and focus scripts run unasked in a viewer, so their requests to print, open Save As or show a panel are dropped (noted on the console); mouse_down and mouse_up keep them. Returns changed, and the script's alerts, console output, requests and errors.",
        )
        .with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string", "description": "Field name (from form_fields)." },
                "event": { "type": "string", "enum": ["mouse_enter", "mouse_exit", "mouse_down", "mouse_up", "on_focus", "on_blur"] },
                "field_id": {"type":"integer","minimum":0,"maximum":281474976710655u64,"description":"Optional exact field identity from form_fields: of fields sharing the name, the one to run."},
                "widget": { "type": "integer", "minimum": 1, "description": "Widget of the field (1-based, default 1): a radio button of the group, or a copy of the field." },
            }),
            &["doc", "field", "event"],
        )),
        t("js_page", "Run page actions", "Read the document at `page`, as the viewer does when that page becomes the one being read: the actions the page it was at runs as it closes, then this page's open actions (its own, and its annotations' page-open and page-visible actions, which start an animation made with the LaTeX animate package), in the document's JavaScript context, which buttons, the console and timers share. Fields the actions show or hide change only how the document is shown, and page_render draws them so; values they change are applied as one undoable step. Returns the actions' alerts, console output, requests and errors, the pages showing a field they showed or hid, and when the next timer falls due on the script clock (js_advance moves it).")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 } }), &["doc", "page"])),
        t("js_advance", "Advance the script clock", "Move the document's script clock on by `ms` milliseconds and run the timers its scripts set (app.setInterval, app.setTimeOut) as they fall due on the way, in order, as the viewer runs them over time: an animation shows its next frames. Fields timers show or hide change only how the document is shown, and page_render draws them so. A timer's alerts and requests go to its console output instead. Returns how many timers ran, their console output and errors, the pages showing a field they showed or hid, the clock, and when the next timer falls due.")
            .with(schema(json!({ "doc": doc(), "ms": { "type": "number", "minimum": 0, "maximum": 3600000 } }), &["doc", "ms"])),
        t("js_document_scripts", "Document JavaScripts", "List the document-level JavaScripts (name and source), which define functions field scripts use.")
            .ro()
            .cmd("tools.document_js")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_javascripts", "List all JavaScripts", "List every JavaScript in the document in one place: the named document scripts, the open action, document actions (Will Close, Will Save, Did Save, Will Print, Did Print), and field, link, annotation, page and bookmark actions. Each has an `id` for doc_javascript_edit, its `kind`, `trigger`, where it lives (`field`, `page`, `name`) and its `code` (null when the action holds no readable text; `truncated` when longer than 1 MiB). Reads only; nothing is run. At most 5000 scripts are listed, and page annotations are visited up to a limit; a chain of actions is read to 256 steps, a document script name tree and a field tree to 100,000 nodes (or 100,000 `/Kids` entries of one node), field and outline nesting to 64 levels, and an outline to 100,000 items (`capped` says any of these limits was hit, and so some scripts may not be listed). Each entry's `exact` says its `code` is the script's text exactly as stored (a string that decodes cleanly, or a stream that is plain UTF-8 with no byte-order mark); a stream in another encoding is read with replacement characters and is not exact. Field names, document script names and bookmark titles are read within 16 MiB of stored text and copied within another 16 MiB (`max_label_bytes`); a script past either is listed with its `field` or `name` null and counted in `names_left_out` (for the whole document, even when `kind` limits the list). XFA form scripts are not included.")
            .ro()
            .cmd("tools.javascripts")
            .with(schema(
                json!({ "doc": doc(), "kind": { "type": "string", "enum": ["document", "open_action", "document_action", "field", "link", "annotation", "page", "bookmark"] } }),
                &["doc"],
            )),
        t("doc_javascript_edit", "Edit or remove a JavaScript", "Replace (`action` set, with `code`, at most 1 MiB) or remove (`action` remove) the JavaScript with `id` from doc_javascripts, as one undoable edit that keeps every other key and action. `expect` must be the script's `fingerprint` from doc_javascripts: if the script at `id` is another one now, nothing changes and you are told to list again. Nothing is run. Removing an action leaves the action chained after it in its place (a named script then keeps its name); removing the last name of a name tree node repairs the tree. Setting an action shared by several places changes only this place. Ids are routes into the document, so list again after any edit.")
            .cmd("tools.javascripts")
            .with(schema(
                json!({ "doc": doc(), "id": { "type": "string", "minLength": 1 }, "expect": { "type": "string", "minLength": 1 }, "action": { "type": "string", "enum": ["set", "remove"] }, "code": { "type": ["string", "null"] } }),
                &["doc", "id", "expect", "action"],
            )),
        t("doc_javascript_replace", "Find and replace in all JavaScripts", "Replace every occurrence of the plain text `find` (at most 1024 bytes) with `replace` (at most 64 KiB, may be empty) in every JavaScript doc_javascripts lists, as one undoable edit that keeps every other key and action of each script. Case is matched unless `match_case` is false, which folds only the ASCII letters. Occurrences are found left to right without overlapping. `dry_run` returns what would change and writes nothing. Nothing is run. Returns `searched` (listed scripts read whole and exactly), `occurrences`, `changed` (each script that would read differently, once, with its `id`, `kind`, `trigger` and `occurrences`; two ids that lead to one shared dictionary or action are one script, listed under the first), `applied` and `skipped_unreadable`: scripts that were not searched and are left as they are because their code could not be read whole and exactly (no readable text, over 1 MiB, past the listing's 16 MiB of code, a stream that is not plain UTF-8 such as PDFDocEncoding or UTF-16 or one with a byte-order mark, or a string that does not decode cleanly). A changed script is written as a string in its `/JS`: a stream `/JS` is not kept as a stream, and the old stream is left in the file, not referenced by that action. An action that several places refer to changes for all of them. A replace that finds nothing, or whose result reads as the script already does, changes nothing and adds no undo step. Refused with nothing changed when `find` is empty or equals `replace` (with case matched), when a rewritten script would pass 1 MiB or the rewritten scripts together 16 MiB, when the script listing hits a limit (over 5000 scripts, the page annotation visit limit, or a chain, name tree, field tree, outline or array past its limit; doc_javascripts reports `capped`), or when a found script cannot be written back. Ids are routes into the document, so list again after a replace. XFA form scripts are not included.")
            .cmd("tools.javascripts")
            .with(schema(
                json!({ "doc": doc(), "find": { "type": "string", "minLength": 1 }, "replace": { "type": "string" }, "match_case": { "type": "boolean" }, "dry_run": { "type": "boolean" } }),
                &["doc", "find", "replace"],
            )),
        t("js_set_document_script", "Edit a document JavaScript", "Add or replace the document-level JavaScript `name` with `script`, or delete it (script omitted). Undoable.")
            .cmd("tools.document_js")
            .with(schema(json!({ "doc": doc(), "name": { "type": "string", "minLength": 1 }, "script": { "type": "string" } }), &["doc", "name"])),
        t("form_set_script", "Set a field's JavaScript", "Field Properties ▸ Run custom script: set field's JavaScript for event keystroke, format, validate or calculate (the field's actions; calculated fields join the calculation order) or mouse_up (a button's action). Omit script to remove it. The scripts use Acrobat's object model (event.value, event.rc, getField, util.printf, …) and run when the field changes. Undoable.")
            .cmd("form.prepare")
            .with(schema(
                json!({ "doc": doc(), "field": { "type": "string" }, "event": { "type": "string", "enum": ["keystroke", "format", "validate", "calculate", "mouse_up"] }, "script": { "type": "string" } }),
                &["doc", "field", "event"],
            )),
        t("doc_export_office", "Export to Word, Excel, PowerPoint, HTML, RTF, Markdown or XML", "Export a PDF ▸ Word (.docx), Excel (.xlsx: detected tables as cells, paragraphs as rows; numbers, amounts, percentages and unambiguous dates become values Excel computes with, shown as on the page, anything else stays text; images left out), PowerPoint (.pptx, one slide per page), HTML (.html, one file with images inline), RTF (.rtf), Markdown (.md or .markdown: pipe tables, images left out) or XML (.xml: a page element per page holding heading, paragraph and table elements; pictures, colours and positions left out), chosen by path's extension: text, headings, bold and italic. HTML uses rich styling by default; set html_mode to simple for CSS-free headings, paragraphs, emphasis and tables. Simple HTML keeps text and inline images but omits colour and layout styling. Word uses inferred tables, bordered only along the grid lines the page draws, and positioned editable shapes on pages with artwork, rotated or large text; each source page retains its size. Font matching and vector graphics remain limited. Export reads forms 50 deep and up to 50 000 a page, counting forms the page draws itself. Pages that go past either limit, or that have pictures past what one export may hold or decode, are listed in truncated_pages, with a warning; what was left out is missing. Scanned pages (a picture, no text of their own) are recognized first, so their words are in the export; the document is not changed. recognize_scans false skips that; recognized_words reports how many were read, and a warning says why when they could not be.")
            .cmd("export.docx")
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" }, "sheets": { "type": "string", "enum": ["document", "page"], "description": "Excel only: one sheet for the whole document (default) or a sheet per page." }, "html_mode": { "type": "string", "enum": ["rich", "simple"], "default": "rich" }, "recognize_scans": { "type": "boolean", "default": true, "description": "Recognize the text of scanned pages first." } }), &["doc", "path"])),
        t("pdfa_verify", "Verify PDF/A", "Standards ▸ Verify PDF/A compliance: the PDF/A-2b or 3b rules the document breaks (ISO 19005 clause, message, page, whether Save as PDF/A can fix it), plus what it declares. Fails, rather than reporting compliant, on a document whose objects could not be read.")
            .ro()
            .cmd("standards.pdfa")
            .with(schema(json!({ "doc": doc(), "level": { "type": "string", "enum": ["2b", "3b"], "description": "Default 2b." } }), &["doc"])),
        t("print_inks", "List inks", "Read only. Every ink a Separation or DeviceN colour space names: its name, whether it is a process ink (Cyan, Magenta, Yellow, Black), the family of each alternate space it is defined with (more than one means the definitions disagree), and the 1-based pages whose resources, forms, patterns, Type 3 fonts or annotation appearances name it. A page counts whether or not its content paints with the ink; an ink no page draws from has no pages. All and None aren't inks. A name's # and any bytes that aren't UTF-8 are written #XX, as in a PDF name. At most 1024 spot inks are listed, the rest counted in dropped; a process ink that is named is always listed, as the limit counts only spot inks. complete is false when a walk stopped at a limit (its allowance, its depth, more than 16 alternates for one ink, or a DeviceN space naming more than 32 colorants, past which its names aren't read); it covers the pages the page tree yields, and a reference to a missing object counts as empty.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("pdfx_verify", "Verify PDF/X (identification and structure)", "Standards: reads what the document declares (GTS_PDFXVersion and GTS_PDFXConformance in the document information, pdfxid: in XMP) and lists what stands between it and PDF/X-1a, PDF/X-3 or PDF/X-4 (version: x1a, x3 or x4; the declared one by default): identification, a GTS_PDFX output intent, Trapped True or False (document information or XMP), PDF/X-1:2001 with its PDF/X-1a:2001 conformance, a TrimBox or ArtBox (not both) on every page, the file identifier, no encryption, fonts embedded, and no transparency (X-1a and X-3). Page findings stop at 50 per rule. Report only: nothing is changed or converted, and no findings does not make a file PDF/X, since colour spaces, profile contents and the standard's other conditions are not read (the note says so). PDF/X-5 and PDF/X-6 are not checked.")
            .ro()
            .with(schema(json!({ "doc": doc(), "version": { "type": "string", "enum": ["x1a", "x3", "x4"], "description": "The version to check against. Default: the one the document declares." } }), &["doc"])),
        t("print_readiness", "Print readiness", "Verification only. Reports effective image resolution where each image is drawn (not against the page size; below 300 ppi, or the given min_ppi, is a warning, and below the lesser of 150 and min_ppi a failure), page boxes and bleed past the trim, output intents, fonts that are not embedded (also one font-not-embedded warning naming up to eight font names a resource dictionary lists), the PDF/A-2b structural result, and ink checks read from the page content's vector colours: bleed under 2 mm (or the given min_bleed_mm) where a TrimBox is set, total ink above 300% (or the given ink_limit), text in rich black (invisible text is ignored), overprint, and the spot colours selected with cs (not colours inside images, shadings, patterns, Indexed bases or annotation appearances). Does not modify the document, embed fonts, invent a press profile, or check PDF/X. Fails, rather than reporting a clean result, on a document whose objects could not be read.")
            .ro()
            .cmd("prepress.readiness")
            .with(schema(json!({ "doc": doc(), "ink_limit": { "type": "number", "minimum": 100, "maximum": 400, "description": "Total ink limit in percent for the ink-total finding (C + M + Y + K). Default 300; uncoated stock is often 240, coated 340." }, "min_bleed_mm": { "type": "number", "minimum": 0, "maximum": 50, "description": "Least bleed, in millimetres past the trim on a page's tightest side, before the page-bleed finding warns. Default 2; 0 turns the finding off. Pages without a TrimBox are still only noted." }, "min_ppi": { "type": "number", "minimum": 36, "maximum": 1200, "description": "Least effective resolution, in pixels per inch, an image may be drawn at before the image-ppi finding warns. Default 300. An image below the lesser of 150 and this value is reported as a fail instead of a warning, so 100 accepts a 120 ppi image." } }), &["doc"])),
        t("pdfa_convert", "Save as PDF/A", "Standards ▸ Save as PDF/A: fix what can be fixed for PDF/A-2b or 3b (XMP identification and metadata, an sRGB output intent, forbidden actions and JavaScript, annotation print flags, image interpolation, encryption, the file header, the file identifier). Returns what was fixed and what remains (e.g. fonts that aren't embedded). Conversion adds a PDF/A identification only when nothing remains: with problems left, a file keeps the identification it already had, and a warning says which. Undoable; save the document to keep it.")
            .cmd("standards.pdfa")
            .with(schema(json!({ "doc": doc(), "level": { "type": "string", "enum": ["2b", "3b"] } }), &["doc"])),
        t("standards_remove_id", "Remove PDF/A or PDF/X identification", "Remove what identifies the document as PDF/A (its pdfaid: XMP properties) or PDF/X (GTS_PDFXVersion and GTS_PDFXConformance, in the document information and as pdfxid: or pdfx: XMP properties), e.g. after edits it no longer meets. Output intents and other metadata stay. Fails when the document declares nothing of the kind. Undoable.")
            .with(schema(json!({ "doc": doc(), "standard": { "type": "string", "enum": ["pdfa", "pdfx"] } }), &["doc", "standard"])),
        t("action_list", "List actions", "Action Wizard: the built-in actions (name, description, steps) and every step an action can use (id, label, whether it takes a text argument).")
            .ro()
            .cmd("actions.wizard")
            .with(schema(json!({}), &[])),
        t("action_export", "Export an action", "Action Wizard ▸ Export: write a built-in action (action: its name), an action of another action file (file) or a list of steps ([{step, arg}]) to path as an action file, under name when given. The Action Wizard imports it, and action_run runs it with file.")
            .cmd("actions.wizard")
            .with(schema(
                json!({
                    "action": { "type": "string" },
                    "file": { "type": "string" },
                    "steps": { "type": "array", "items": { "type": "object", "properties": { "step": { "type": "string" }, "arg": { "type": "string" } }, "required": ["step"] } },
                    "name": { "type": "string" },
                    "path": { "type": "string" },
                }),
                &["path"],
            )),
        t("action_run", "Run an action", "Action Wizard: run a built-in action (action: its name), an action from an action file (file, with action naming it when the file holds several) or a list of steps ([{step, arg}], ids from action_list) on each PDF in paths, or on every PDF directly in from_folder (not its sub-folders; capped says the folder held more than one run takes), with values filling the arguments the action leaves blank (one for each, in step order; an instruction step changes nothing), writing the results into folder under the same names. Returns each file's step log or error. If the folder cannot be made, the error names it. If a result cannot be published, the files this call published are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\").")
            .cmd("actions.wizard")
            .with(schema(
                json!({
                    "action": { "type": "string" },
                    "file": { "type": "string", "description": "An action file, as action_export or the Action Wizard's Export writes it." },
                    "values": { "type": "array", "items": { "type": "string" } },
                    "steps": { "type": "array", "items": { "type": "object", "properties": { "step": { "type": "string" }, "arg": { "type": "string" } }, "required": ["step"] } },
                    "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "from_folder": { "type": "string", "description": "Instead of paths: a folder whose PDFs the action runs on." },
                    "folder": { "type": "string" },
                }),
                &["folder"],
            )),
        t("doc_compare", "Compare files", "Compare the text of two open documents: other is the older version, doc the newer. Returns counts and each change (replaced, inserted, deleted) with the old and new text, pages (1-based) and rectangles (points, origin bottom-left). Optionally compare only a page range of each document (other_from/other_to for the older, doc_from/doc_to for the newer); changes still report each document's own page numbers, and a range that is reversed, below 1 or past the last page is refused. kinds limits what is returned to some of replaced, inserted, deleted and visual: the changes list, the counts and the visual regions leave out the others; \"hidden\" counts the replaced, inserted and deleted changes that were left out (visual regions are just omitted); the comparison cannot tell images, formatting or background changes from each other, so they are all visual. With visual on, each region has a cause: \"annotation\" when it overlaps a comment (markup) annotation that only one of the two files has on that page (added, removed, moved or edited; form fields, links and media are not looked at), otherwise \"other\". causes (a list of annotation and other; default both, an empty list or another name is refused) returns only regions of those causes and hidden_visual counts the regions it left out; it needs visual, and the kinds filter, report and Mark as comments do not use it. A region's rect is on the newer page; old_rect, given when it differs (pages of another size, rotation or boxes), is the same region on the older page. ignore_case treats words that differ only in letter case as the same word in the text comparison; the visual comparison still sees the different pixels. ignore_punctuation does the same for words that differ only in sentence punctuation (. , ; : ! ? quotes, brackets, hyphens and dashes, ellipsis, guillemets, CJK stops). Kept, because they change a figure or name: symbols ($ + = < > ^ | ~), # % & @ * / \\, the section sign, per mille, primes, the fraction slash, a . or , between two digits (10.5 is not 105) and a dash before a digit (-5 is not 5). Words of only punctuation equal one another but never a missing word or a word with any other character. Scanned pages (a picture and no text of their own) are read by text recognition first (recognized_words; recognition can misread) without changing either document; recognize_scans false compares only the text the files have. pages (1-based) compares only the words on those pages of both documents and looks only at them; it cannot be combined with doc_from/doc_to/other_from/other_to, ignore_case or ignore_punctuation, and scanned pages are not read with it (a warning says so).")
            .ro()
            .cmd("doc.compare")
            .with(schema(json!({ "doc": doc(), "recognize_scans": { "type": "boolean" }, "other": { "type": "integer", "description": "The older document (from doc_open)." }, "pages": pages("to compare, the same page numbers of both documents (default: all); cannot be combined with the page ranges, ignore_case or ignore_punctuation"), "limit": { "type": "integer", "minimum": 1, "description": "List at most this many changes (default 500)." }, "visual": { "type": "boolean", "description": "Also compare how pages look (page n with page n): regions that differ visually, and each compared page's similarity (SSIM on brightness, to 4 decimals: 1 for the same look, lower the more they differ; null when a page could not be compared). A change of colour alone that keeps the brightness, or a difference too small to show at 4 decimals, still scores 1, so 1 does not prove the pages look the same. With page ranges the pages of the two ranges are paired by position (the older range's first page with the newer range's first page, and so on, as many pairs as the shorter range has) and each region reports page (newer), old_page and cause (annotation or other)." }, "ignore_case": { "type": "boolean", "description": "Treat words that differ only in letter case as equal (default false). Changes still show each file's own text." }, "ignore_punctuation": { "type": "boolean", "description": "Treat words that differ only in sentence punctuation as equal (default false). Symbols, a . or , between digits, a dash before a digit, per mille, primes, the fraction slash and the section sign are kept, so changed figures still differ. Changes still show each file's own text." }, "causes": { "type": "array", "items": { "type": "string" }, "description": "With visual: the causes of visual regions to return, from annotation, other (default both). Regions of the other causes are left out and counted in hidden_visual. An empty list or any other name is refused." }, "kinds": { "type": "array", "items": { "type": "string" }, "description": "Kinds of change to include, from replaced, inserted, deleted, visual (default: all four). Visual differences are regions that look different; images, annotations, formatting and background or header/footer changes are not told apart by this filter and all count as visual. An empty list or any other name is refused." }, "doc_from": { "type": "integer", "minimum": 1, "description": "First page of the newer document to compare (1-based; default 1)." }, "doc_to": { "type": "integer", "minimum": 1, "description": "Last page of the newer document to compare (inclusive; default its last page)." }, "other_from": { "type": "integer", "minimum": 1, "description": "First page of the older document to compare (1-based; default 1)." }, "other_to": { "type": "integer", "minimum": 1, "description": "Last page of the older document to compare (inclusive; default its last page)." } }), &["doc", "other"])),
        t("doc_compare_report", "Compare report", "Write the compare summary report (a PDF listing every change, each with the older and the newer document's own page) to path. Optionally compare only a page range of each document (other_from/other_to for the older, doc_from/doc_to for the newer); the report names the ranges, and a range that is reversed, below 1 or past the last page is refused. kinds (replaced, inserted, deleted, visual) lists only those kinds; the report then says which kinds it shows, how many changes it hid and the number of visual differences, and that images, annotations and formatting are not told apart from them. Scanned pages are read by text recognition first, as in doc_compare (recognize_scans false turns it off); the report says when it did. pages lists only the changes between those pages (as in doc_compare); it cannot be combined with the page ranges or kinds, and scanned pages are not read with it.")
            .cmd("doc.compare")
            .with(schema(json!({ "doc": doc(), "recognize_scans": { "type": "boolean" }, "other": { "type": "integer" }, "path": { "type": "string" }, "pages": pages("to compare (default: all); cannot be combined with the page ranges or kinds"), "kinds": { "type": "array", "items": { "type": "string" }, "description": "Kinds of change to include, from replaced, inserted, deleted, visual (default: all four). Visual differences are regions that look different; images, annotations, formatting and background or header/footer changes are not told apart by this filter and all count as visual. An empty list or any other name is refused." }, "doc_from": { "type": "integer", "minimum": 1, "description": "First page of the newer document to compare (1-based; default 1)." }, "doc_to": { "type": "integer", "minimum": 1, "description": "Last page of the newer document to compare (inclusive; default its last page)." }, "other_from": { "type": "integer", "minimum": 1, "description": "First page of the older document to compare (1-based; default 1)." }, "other_to": { "type": "integer", "minimum": 1, "description": "Last page of the older document to compare (inclusive; default its last page)." } }), &["doc", "other", "path"])),
        t("doc_compare_mark", "Mark differences as comments", "Add the differences from other (older) to doc (newer) as comments in doc: highlights over replaced (blue) and inserted (green) text, notes where text was deleted (red), authored Compare. Undoable. Optionally mark only the changes between a page range of each document (other_from/other_to for the older, doc_from/doc_to for the newer); the comments go on the newer document's own pages, and a range that is reversed, below 1 or past the last page is refused. kinds (replaced, inserted, deleted, visual) marks only those kinds of text change; visual differences are regions with no text and are never marked, so a kinds of only visual marks nothing. Scanned pages are read by text recognition first, as in doc_compare (recognize_scans false turns it off). pages marks only the changes between those pages, one page at a time (one undo step per page marked); it cannot be combined with the page ranges or kinds, and scanned pages are not read with it.")
            .cmd("doc.compare")
            .with(schema(json!({ "doc": doc(), "recognize_scans": { "type": "boolean" }, "other": { "type": "integer" }, "pages": pages("to compare (default: all); cannot be combined with the page ranges or kinds"), "kinds": { "type": "array", "items": { "type": "string" }, "description": "Kinds of change to include, from replaced, inserted, deleted, visual (default: all four). Visual differences are regions that look different; images, annotations, formatting and background or header/footer changes are not told apart by this filter and all count as visual. An empty list or any other name is refused." }, "doc_from": { "type": "integer", "minimum": 1, "description": "First page of the newer document to compare (1-based; default 1)." }, "doc_to": { "type": "integer", "minimum": 1, "description": "Last page of the newer document to compare (inclusive; default its last page)." }, "other_from": { "type": "integer", "minimum": 1, "description": "First page of the older document to compare (1-based; default 1)." }, "other_to": { "type": "integer", "minimum": 1, "description": "Last page of the older document to compare (inclusive; default its last page)." } }), &["doc", "other"])),
        t("form_detect_fields", "Detect form fields", "Prepare a form ▸ automatic field detection: find the blanks a printed form asks to be filled (underscore runs, dotted leaders, lines, empty boxes, rows of comb boxes, small squares for check boxes, rows or columns of two or more small outlined circles for radio buttons (not on scanned pages); on scanned pages read from the pixels) and name each field from its label. With add (default true) the fields are created as one undoable step; otherwise they are only proposed. Returns page (1-based), kind, name and rect (points, origin bottom-left); a row of comb boxes is one text field with comb set to its number of cells, created with the comb flag and that character limit. A radio button is kind radio with export (its choice); the buttons of one group share name.")
            .cmd("form.detect")
            .with(schema(json!({ "doc": doc(), "pages": pages("to look at (default: all)"), "add": { "type": "boolean" } }), &["doc"])),
        t("form_actions", "Field actions", "Field Properties ▸ Actions: the field's action for each trigger (mouse_up, mouse_down, mouse_enter, mouse_exit, on_focus, on_blur).")
            .ro()
            .cmd("form.prepare")
            .with(schema(json!({ "doc": doc(), "field": { "type": "string" } }), &["doc", "field"])),
        t("form_submit_actions", "Field submit actions", "Read what a field's Submit a Form actions ask for, without sending anything: for each trigger (mouse_up, mouse_down, mouse_enter, mouse_exit, on_focus, on_blur) whose action is a Submit a Form action, its url (empty when /F is absent, a name, a number or a dictionary with no /F string; url_too_long when the address is over 64 KiB, then not copied), format (fdf, html, xfdf or pdf; when several format bits are set the specification's rules give PDF, then XFDF, then HTML: SubmitPDF makes all other flags ignored except GetMethod, and ExportFormat is meaningful only when SubmitPDF and XFDF are clear), fields (all; only a list; every field except a list, with the names; or too_many past the 65,536 entries or 4 MiB of names a field list may hold, then not listed) and the other choices of /Flags (get_method, include_no_value_fields, submit_coordinates, include_append_saves, include_annotations, canonical_format, excl_non_user_annots, excl_f_key, embed_form) with the raw flags. The booleans are reported as set, whether or not the format uses them: with pdf the whole document is sent and only get_method applies; get_method and submit_coordinates are for html only; include_append_saves, include_annotations, excl_f_key and embed_form for fdf only; excl_non_user_annots only with include_annotations. A field named by reference is listed by its fully qualified name (partial names up the /Parent chain, joined by dots); entries that name nothing (a reference to nothing, a dictionary with no /T, a number, null) are left out and counted in fields_left_out, so an empty list can come from a non-empty /Fields. unmatched counts the entries of an only or except list that match no field of the form: a name matches a field's fully qualified name or a dotted ancestor of one, exactly and letter for letter, repeats each counted (0 for all and too_many). The fields of the form are those the form reader returns (terminal text, button, choice and signature fields from /Fields, and widgets only the pages list); a field with no or an unknown /FT, one deeper than 64 levels, or a parent whose only kids are such fields is not read, so a name for it counts as unmatched and the count can be too high. A reference to a field under a parent whose /T is empty is named without the empty part, as the field list is. Reads only the field's first widget and the action a trigger starts, not actions chained after it.")
            .ro()
            .cmd("form.prepare")
            .with(schema(json!({ "doc": doc(), "field": { "type": "string" } }), &["doc", "field"])),
        t("form_set_actions", "Set field actions", "Field Properties ▸ Actions: replace the field's actions. Each item: trigger (mouse_up, mouse_down, mouse_enter, mouse_exit, on_focus, on_blur) and one of javascript (source), url, reset (field names; [] for all), menu (exactly one of Print, NextPage, PrevPage, FirstPage, LastPage; any other name is refused), page (1-based), show / hide (field names), submit (URL). Triggers not listed lose their action. Undoable.")
            .cmd("form.prepare")
            .with(schema(
                json!({ "doc": doc(), "field": { "type": "string" }, "actions": { "type": "array", "items": { "type": "object", "properties": {
                    "trigger": { "type": "string", "enum": ["mouse_up", "mouse_down", "mouse_enter", "mouse_exit", "on_focus", "on_blur"] },
                    "javascript": { "type": "string" }, "url": { "type": "string" }, "reset": { "type": "array", "items": { "type": "string" } },
                    "menu": { "type": "string" }, "page": { "type": "integer", "minimum": 1 }, "show": { "type": "array", "items": { "type": "string" } },
                    "hide": { "type": "array", "items": { "type": "string" } }, "submit": { "type": "string" } }, "required": ["trigger"] } } }),
                &["doc", "field", "actions"],
            )),
        t("js_enabled", "JavaScript on or off", "Preferences ▸ JavaScript ▸ Enable Acrobat JavaScript: set it with `enabled`, or read it. With JavaScript off, field scripts other than Acrobat's AF calls don't run.")
            .with(schema(json!({ "enabled": { "type": "boolean" } }), &[])),
        t("identity", "Identity (name, email and login name)", "Preferences ▸ Identity: who is using PdfCraft. Set `name`, `email` and `login_name` (each at most 200 characters after surrounding spaces are trimmed; an empty string clears it), or read them. The name is the default author of comments, stamps, measurements, redaction marks and Fill & Sign marks when a call gives no `author` (PdfCraft when unset), and the default text of a typed signature or its initials in fill_sign_add when `text` is omitted. The email is the default `contact` of sign_document (the signature's contact information). The login name is a separate setting of this session, empty by default (the desktop app's default author comes from the operating system's login, which these tools do not read): it is read only by `author_from_login_name` (Preferences ▸ Commenting ▸ Always use Log-in Name for Author name, off by default), which, when true and a login name is set, makes the login name rather than the name the default author named above, including for replies, review statuses and marked-state changes (the name is still the typed signature's text); with no login name set the name is used. A call changes only the settings it names and is refused whole when any value is too long or of the wrong type. Returns name, email, login_name, author_from_login_name and the author a call without `author` uses. Held by this tool session only and not kept between runs; the desktop app keeps its own Identity settings (Preferences or `--author`), which these tools do not read. Acrobat's title and organization are not offered: nothing in PdfCraft reads them.")
            .with(schema(json!({ "name": { "type": "string", "description": "At most 200 characters after trimming." }, "email": { "type": "string", "description": "At most 200 characters after trimming." }, "login_name": { "type": "string", "description": "At most 200 characters after trimming; empty clears it." }, "author_from_login_name": { "type": "boolean", "description": "Author new comments as the login name (when one is set)." } }), &[])),
        t("grid_preferences", "Grid preferences (Units & Guides)", "Preferences ▸ Units & Guides ▸ Grid, for this tool session: the grid doc_grid_snap uses for any of spacing, subdivisions, offset_x and offset_y that a call leaves out. Give any of `spacing` (distance between main lines, in `unit`: pt, in, mm or cm, default pt), `subdivisions` (1 to 100), `offset_x` and `offset_y` (in `unit`) to store them; one you leave out stays as stored, or is 72 points (one inch), 1 and 0 when nothing is stored yet. `clear: true` forgets the stored grid (not together with grid values). Give nothing to read it. A value is converted from `unit` as doc_grid_snap does (5080 mm is exactly 14,400 points), and an offset of -0 is stored as 0. The grid is checked as doc_grid_snap checks one (spacing 0.01 to 14,400 points, subdivisions 1 to 100, lines no closer than 0.01 point, offsets within a million points); a call that is refused for a bad value, a wrong type or an unknown unit stores nothing. Returns { set: false } when nothing is stored, else { set: true, spacing_pt, subdivisions, pitch_pt, offset_x_pt, offset_y_pt }, always in points. Held by this session only and not kept between runs; no document is touched. The desktop app has no grid, so these settings change no drawing there; Acrobat's grid colour and its separate height between lines are not offered (the grid is square).")
            .with(schema(json!({
                "spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Distance between main lines, in unit: 0.01 to 14,400 points." },
                "unit": { "type": "string", "enum": ["pt", "in", "mm", "cm"], "description": "The unit of spacing and the offsets (default pt)." },
                "subdivisions": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Equal parts a spacing is divided into." },
                "offset_x": { "type": "number", "description": "Where a vertical line runs, from the left edge, in unit." },
                "offset_y": { "type": "number", "description": "Where a horizontal line runs, from the top edge, in unit." },
                "clear": { "type": "boolean", "description": "Forget the stored grid." }
            }), &[])),
        t("form_preferences", "Forms preferences", "Preferences ▸ Forms: set `highlight_fields` (Highlight fields; what form scripts read as app.runtimeHighlight) and `auto_complete` (`off`, the default, or `basic`), or read them. With auto_complete basic, the value form_fill stores in plain text fields is remembered for this session, and `suggest` returns the remembered entries that begin with the text given (ignoring case). Never remembered: password, comb, file-select, multi-line, rich-text, read-only, signature, formatted, calculated or validated fields, and text that is empty, over 200 characters or has a control character; at most 200 entries are kept. `entry_count` is always returned; `list_entries` also returns them, `forget_entry` removes one (an error when it is not remembered) and `clear_entries` removes all. Every argument is checked before any is applied, so a refused call changes nothing. The highlight colour, the required-field border colour and the field tooltips only change how the desktop viewer draws pages; they have no headless effect and are set in the app (Preferences ▸ Forms, or `ui.set` with --field-highlight-color, --required-field-color and --form-tooltips on the control channel).")
            .with(schema(json!({ "highlight_fields": { "type": "boolean" }, "auto_complete": { "type": "string", "enum": ["off", "basic"] }, "suggest": { "type": "string" }, "list_entries": { "type": "boolean" }, "forget_entry": { "type": "string" }, "clear_entries": { "type": "boolean" } }), &[])),
        t("ocr_recognize", "Recognize text (OCR)", "Scan & OCR ▸ Recognize text: render pages, read the words in them and add them as invisible text over the page image, so scanned pages become searchable and selectable (a searchable image; the image is not changed). Pages that already have text are skipped unless skip_text_pages or force_ocr say otherwise; words overlapping existing text are omitted and counted as already_on_page. With output_mode \"editable\" nothing is applied: a NEW document of visible text at the recognised boxes is written to out (which must not be the source; empty pages stay blank). engine and strategy choose the readers (an engine that cannot run is an error named up front); the four preprocessing flags clean the raster first. region reads just that part of one page ([x0, y0, x1, y1] in points from the top-left of the displayed page). Returns each page's recognised text, word count or why it was skipped. Needs the engines (ocr_status). Searchable output is undoable as one step.")
            .cmd("ocr.recognize")
            .with(schema(
                json!({
                    "doc": doc(),
                    "pages": pages("to recognise (default: all)"),
                    "dpi": { "type": "number", "minimum": 72, "maximum": 600, "description": "Resolution pages are read at (default 300; a scanned page is read at most at its own resolution)." },
                    "language": ocr_language(),
                    "engine": ocr_engine(),
                    "model": ocr_model(),
                    "strategy": { "type": "string", "enum": ["primary", "confidence", "rover"], "description": "How two engines' readings combine: primary = the first engine alone; confidence = the second engine joins when the first reading's mean confidence is under 70 or unknown; rover = both always read, merged. Default: confidence with engine auto, primary otherwise." },
                    "output_mode": { "type": "string", "enum": ["searchable", "editable"], "description": "searchable (default): invisible text over the pages of the open document. editable: a NEW <document>_ocr-style file of visible text written to out; the source is not touched." },
                    "out": { "type": "string", "description": "Where the editable output is written (required with output_mode editable; a new file: never the source path, never an existing file)." },
                    "region": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "[x0, y0, x1, y1] in points from the top-left of the displayed page: read only that part. Needs exactly one page." },
                    "skip_text_pages": { "type": "boolean", "description": "Leave pages that already contain text alone (default true)." },
                    "skip_text_files": { "type": "boolean", "description": "Batch: leave whole files that already contain text alone (they come back skipped, not read)." },
                    "force_ocr": { "type": "boolean", "description": "Read pages and files even when the skip options would leave them alone (default false)." },
                    "auto_rotate": { "type": "boolean", "description": "Turn pages scanned sideways or upside down upright before reading (default false)." },
                    "deskew": { "type": "boolean", "description": "Straighten skewed text lines before reading (default false)." },
                    "denoise": { "type": "boolean", "description": "A 3×3 median filter against scan speckle (default false)." },
                    "binarize": { "type": "boolean", "description": "Sauvola binarization: ink to black, paper to white (default false)." },
                }),
                &["doc"],
            )),
        t("ocr_words", "Words of a recognition (for review)", "The words a recognition finds, for inspection without the GUI: per page, each word's text, its box ([x, y, w, h] in points from the top-left of the displayed page), its confidence and band (high >= 90, medium 70–89, low < 70), which engine read it, and whether it is a suspect (low band). suspects counts the words a reviewer should look at first. Changes nothing on the document. retain_review returns a session-local handle for ocr_review_apply (one per document, at most eight; a new retained recognition replaces the old one). Needs the engines (ocr_status).")
            .ro()
            .with(schema(
                json!({
                    "doc": doc(),
                    "retain_review": { "type": "boolean" },
                    "region": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "pages": pages("to read (default: all)"),
                    "dpi": { "type": "number", "minimum": 72, "maximum": 600 },
                    "language": ocr_language(),
                    "engine": ocr_engine(),
                    "model": ocr_model(),
                    "strategy": { "type": "string", "enum": ["primary", "confidence", "rover"] },
                    "auto_rotate": { "type": "boolean" },
                    "deskew": { "type": "boolean" },
                    "denoise": { "type": "boolean" },
                    "binarize": { "type": "boolean" },
                    "skip_text_pages": { "type": "boolean", "description": "Leave pages that already contain text alone (default true)." },
                    "force_ocr": { "type": "boolean", "description": "Read pages even when the skip options would leave them alone (default false)." },
                }),
                &["doc"],
            )),
        t("ocr_review_apply", "Apply or discard reviewed OCR words", "Accept corrected recognition from ocr_words retain_review. Corrections use 1-based page/word positions and text only; empty text removes a word, omitted words keep their original text and boxes. The stored document guard refuses stale, foreign or consumed reviews. Searchable output is one undoable step; editable requires out and writes a new document (out must not exist yet; the review is kept when it does). discard releases the review without applying it. Input is capped at 65536 words and 4 MiB, never truncated.")
            .cmd("ocr.correct")
            .with(schema(json!({ "doc": doc(), "review": { "type": "integer", "minimum": 1 }, "discard": { "type": "boolean" }, "output_mode": { "type": "string", "enum": ["searchable", "editable"] }, "out": { "type": "string" },
                "corrections": { "type": "array", "maxItems": 65536, "items": { "type": "object", "additionalProperties": false, "properties": { "page": { "type": "integer", "minimum": 1 }, "word": { "type": "integer", "minimum": 1 }, "text": { "type": "string" } }, "required": ["page", "word", "text"] } } }), &["doc", "review"])),
        t("ocr_dictionary", "Read or update an OCR review dictionary", "Read or add/remove words in an OCR Verify dictionary file (one case-insensitive word per UTF-8 line). Choose its per-language ocr-dictionary-<language>.txt path. Paths honor root; updates are atomic. Refuses invalid words, over 65536 entries or over 4 MiB. No document changes.")
            .destructive()
            .cmd("ocr.correct")
            .with(schema(json!({ "path": { "type": "string" }, "add": { "type": "array", "maxItems": 65536, "items": { "type": "string" } }, "remove": { "type": "array", "maxItems": 65536, "items": { "type": "string" } } }), &["path"])),
        t("ocr_recognize_files", "Recognize text in multiple files", "Scan & OCR ▸ Recognize text ▸ In multiple files: read every page of each PDF in paths and write the searchable result into folder under the same name. skip_text_files leaves whole files that already contain text alone (they are their own skipped bucket, nothing is written); skip_text_pages leaves single text pages alone; force_ocr reads regardless of both. Every output name is checked before the first page is read: two paths sharing a file name (from different folders) are refused, and a file of that name already in folder aborts the batch, with the names in the error. The folder is made after the engines are built, so a batch that cannot start leaves no folder; if the folder cannot be made, the error names it. If an output cannot be written, the outputs this call wrote to a free name are removed again, and the folder if the call made it (what could not be removed is listed after the error as \"could not remove\"). Each written file carries a low_confidence note when words at or under 60 confidence sit on it (1-based sorted pages). Returns, per file, the output path, word count, skipped pages or the error, plus recognized/words/skipped_files totals. Needs the engines (ocr_status).")
            .cmd("ocr.recognize_batch")
            .with(schema(
                json!({
                    "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "folder": { "type": "string" },
                    "dpi": { "type": "number", "minimum": 72, "maximum": 600 },
                    "language": ocr_language(),
                    "engine": ocr_engine(),
                    "model": ocr_model(),
                    "strategy": { "type": "string", "enum": ["primary", "confidence", "rover"] },
                    "skip_text_pages": { "type": "boolean", "description": "Leave pages that already contain text alone (default true)." },
                    "skip_text_files": { "type": "boolean", "description": "Leave whole files that already contain text alone (default false)." },
                    "force_ocr": { "type": "boolean", "description": "Read even where the skip options would leave things alone (default false)." },
                    "auto_rotate": { "type": "boolean" },
                    "deskew": { "type": "boolean" },
                    "denoise": { "type": "boolean" },
                    "binarize": { "type": "boolean" },
                }),
                &["paths", "folder"],
            )),
        t("ocr_status", "OCR status", "Whether text recognition is available, where it looks for models (release packages include them; a source build fetches them with `cargo xtask models`; PDFCRAFT_MODELS overrides), its languages, and the engines: ocrs (built in, models) and tesseract (an installed program, with its path).")
            .ro()
            .cmd("ocr.recognize")
            .with(schema(json!({}), &[])),
        t("ocr_engines", "OCR engines", "List every engine a recognize tool's engine or model may name: ocrs (built in), tesseract (an installed program) and each OCR add-on found in the ocr-addons folder of each model search directory (ocr_models). Returns each engine's name, engine, source (built-in, program or add-on), label, the language codes it reads (an add-on's as its manifest states them; empty when unstated), its folder, and runnable; one that cannot run says why under unavailable (an engine this build lacks, missing model files, no Tesseract program). An add-on runs only when its manifest lists a SHA-256 for both model files; before it is loaded, every file the manifest lists is checked. An add-on named ocrs or tesseract is reached through model, as engine names the built-in one. Add-on folders skipped or shadowed are listed under notes; folders outside the automation read root are counted under outside, not read. Lists only: nothing is installed, downloaded or loaded.")
            .ro()
            .cmd("ocr.recognize")
            .with(schema(json!({}), &[])),
        #[cfg(not(target_arch = "wasm32"))]
        t("ocr_models", "OCR model add-ons", "List the OCR model add-ons found in folder, or in the ocr-addons folder of each model search directory (ocr_status) when folder is omitted. An add-on is a folder holding a pdfcraft-ocr-model.txt manifest (name, engine, label, languages, version, licence, SHA-256 per file); a folder named ocrs directly under a root is a bare ocrs model. Up to 3 folder levels are searched; links are not followed. Returns each model's name, engine, label, languages, version, licence and folder, and whether every listed file matches its SHA-256 (verified; unverified says why: a mismatch names the file and both digests; files over 1 GiB, or past 4 GiB in one call, are not checked). On a repeated name the first found wins; the others are listed under shadowed with shadowed_by. Folders skipped for a bad manifest, a link, unknown manifest keys or a limit are listed under notes. Roots and folders outside the automation read root are counted under outside, not read. verify false skips the hashing. Lists only: nothing is installed, downloaded or run; a recognize tool reads with an add-on through its engine or model argument (ocr_engines).")
            .ro()
            .cmd("ocr.recognize")
            .with(schema(json!({ "folder": { "type": "string" }, "verify": { "type": "boolean", "description": "Check each listed file's SHA-256 (default true)." } }), &[])),
        t("doc_export_all_images", "Export all images", "Write the images that pages use into a folder (`<name>_Page_<n>_Image_<k>.jpg|png`, n zero-padded to the page count's digits and k to the image count's), each once: JPEG images unchanged, others as PNG with their soft mask as alpha. min_size skips images with fewer pixels on their shorter side. Images that can't be decoded yet (JPEG 2000, separations), or past what one export may decode or hold, are listed under skipped, with the reason. Includes unsaved edits. The folder is made only after min_size is accepted and the images are found. A file already there with one of the names is never replaced: the call is refused, naming it, and nothing is written. If an image file cannot be written, the files this call wrote are removed again, and the folders the call made (the folder and any parent that was missing, deepest first; best effort: a folder that something else put a file in stays, and what could not be removed is listed after the error as \"could not remove\"). Another process writing to the folder meanwhile is not guarded against.")
            .cmd("export.all_images")
            .with(schema(
                json!({
                    "doc": doc(),
                    "folder": { "type": "string" },
                    "pages": pages("whose images to export (default: all)"),
                    "min_size": { "type": "integer", "minimum": 0, "description": "Skip images smaller than this many pixels on their shorter side (default 0)." },
                }),
                &["doc", "folder"],
            )),
        t("doc_export_text", "Export text", "Write the reading-order text of pages to a .txt file (pages separated by form feeds). Scanned pages (a picture, no text of their own) among them are recognized first, so their words are in the file; the document is not changed. recognize_scans false skips that; recognized_words reports how many were read, and a warning says why when they could not be.")
            .cmd("export.text")
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" }, "pages": pages("to export (default: all)"), "recognize_scans": { "type": "boolean" } }), &["doc", "path"])),
        t(
            "fill_sign_add",
            "Fill & Sign: type text or place a mark",
            "Fill in a form that has no fields, as Acrobat's Fill & Sign does: type text (`text`, default 10 pt; `font_size` 4–300 pt; optional `color` as #RRGGBB for text/date, default black; `border` 0–12 pt around it, default none, in its colour or `border_color`), place a check, cross, dot or line, today's date (in Preferences ▸ Date format, see fill_sign_date_format, or `format`; `font_size` also applies), or a signature or initials (either `text` drawn in a script font, or `path` to a local PNG/JPEG image up to 4 MiB and 32 megapixels, scaled down to 4 megapixels, preserving transparency; with `scan: true`, `path` is instead a photo of a signature on paper, within the same limits: the signature is found, and the paper, shadows and table around it are removed, with `sensitivity` 0–100, default 50, picking up fainter ink when higher). `at` [x, y] is in points from the top-left of the page: text's top-left, mark's centre, signature's left edge centred vertically. Image signatures fit within 150 pt wide and 32 pt tall (24 pt for initials). Creates movable, undoable annotations. Typed Thai is drawn from PdfCraft's built-in Thai face (a build without one refuses it); other typed text the standard fonts can't draw is saved and drawn as `?` (`warnings` in the result says so); a typed signature neither the script font nor its fallback can draw is refused (pass `path` instead).",
        )
        .cmd("sign.fill.text")
        .with(schema(
            json!({
                "doc": doc(),
                "page": { "type": "integer", "minimum": 1 },
                "type": { "type": "string", "enum": ["text", "check", "cross", "dot", "line", "date", "signature", "initials"] },
                "at": point(),
                "text": { "type": "string", "minLength": 1 },
                "font_size": { "type": "number", "minimum": 4, "maximum": 300, "description": "For type text or date (default 10 pt)." },
                "color": color(),
                "border": { "type": "number", "minimum": 0, "maximum": 12, "description": "For type text or date: a border around it in points, in the text's colour (default 0, none)." },
                "border_color": { "type": "string", "description": "With border: its own colour, #RRGGBB or a colour name." },
                "border_shape": { "type": "string", "enum": ["rectangle", "oval", "circle"], "description": "With border, for type text or date: the border's shape (default rectangle); an oval or a circle goes around the text." },
                "path": { "type": "string", "description": "PNG or JPEG for signature/initials; pass either path or text." },
                "scan": { "type": "boolean", "description": "With path: scan a photo of a signature on paper (default false)." },
                "sensitivity": { "type": "integer", "minimum": 0, "maximum": 100, "description": "With scan: how faint ink may be, 0–100 (default 50)." },
                "format": { "type": "string", "description": "For type date: this pattern instead of the date-format preference, e.g. \"dd.mm.yyyy\"." },
                "language": { "type": "string", "description": "For type date: month and weekday names in this language code (see fill_sign_date_format) instead of the preference." },
                "author": { "type": "string" },
            }),
            &["doc", "page", "type", "at"],
        )),
        t("fill_sign_date_format", "Date format for Fill & Sign", "Preferences ▸ Date format: the pattern Fill & Sign dates use (default m/d/yyyy). Set it with `format` (Acrobat date codes yyyy yy mmmm mmm mm m dddd ddd dd d, other runs of y, m or d are refused; H h M s t are time letters and need \\ before them; \\ shows the next character as is), or read it. `language` sets the language of month and weekday names (a code from `languages`, or `auto` to follow the app's interface language; English headless). Returns the format, the language, today in them, `unwritable` (characters of today's date that Fill & Sign can't write into a PDF yet, Western European only; fill_sign_add refuses such a date), the ready-made presets and the languages.")
            .with(schema(json!({ "format": { "type": "string", "minLength": 1, "maxLength": 64 }, "language": { "type": "string" } }), &[])),
        t(
            "doc_create",
            "Create a PDF",
            "Create a new, unsaved document and return it like doc_open: `blank` (pages, width, height in points; default 1 US Letter page), `images` (paths of PNG, JPEG, TIFF (every page), GIF or BMP files, one page each at the image's resolution, or every image on a page of one size with page_size) or `text` (a .txt path, or `text` directly; set in Helvetica, or in the bundled Inter face when it has Latin, Greek or Cyrillic letters outside Western European (WinAnsi); other characters are refused) or `markdown` (a .md path, or `text` directly: headings, which become bookmarks, bold, italic, code, lists, quotes, tables, rules and followable web and mail links; a .md file's PNG and JPEG pictures named by a relative path inside its own folder are embedded, any other picture is named where it stood; a letter outside Western European sets the whole document in one face) or `office` (`path` of one Word, Excel, PowerPoint, OpenDocument or RTF file, converted by an installed LibreOffice; refused, with LibreOffice not started, for any other kind of file, and with a message saying what to install when LibreOffice is missing). Save it with doc_save and a path.",
        )
        .with(schema(
            json!({
                "from": { "type": "string", "enum": ["blank", "images", "text", "markdown", "office"] },
                "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                "dpi": { "type": "number", "minimum": 1, "maximum": 1200, "description": "For images: override the embedded resolution without resampling. 72 gives one point per pixel; omit to use each image's resolution (72 when absent)." },
                "text": { "type": "string" },
                "path": { "type": "string", "description": "For text: a .txt file. For markdown: a .md file. For office: the Office document." },
                "pages": { "type": "integer", "minimum": 1, "maximum": 10000 },
                "width": { "type": "number", "minimum": 3 },
                "height": { "type": "number", "minimum": 3 },
                "name": { "type": "string", "description": "Name for the new document (default derived from the source)." },
                "page_size": { "type": ["string", "array"], "items": { "type": "number", "minimum": 3, "maximum": 14400 }, "minItems": 2, "maxItems": 2, "description": "For image files: put each image on a sheet of this size instead of a page as large as the image. A paper name (A4, Letter, Legal, Tabloid, A0-A6, ARCH A-E, ANSI C-E) or [width, height] in points, each between 3 and 14400 (the largest a PDF page may be); the image is scaled to fit and centred." },
                "page_turn": { "type": "boolean", "description": "With page_size: turn the sheet to match each image's orientation, so a landscape photo gets a landscape page (default true)." },

            }),
            &["from"],
        )),
        t("doc_reduce", "Reduce file size", "Write a smaller copy to `path`. With quality=screen (default), colour and grey images above 225 ppi are downsampled to 150 ppi at JPEG quality 60; black-and-white scans use the existing 300 ppi and CCITT Group 4 settings, or 1-bit Flate when smaller. With quality=print, supported unmasked JPEGs use quality 85 and are downsampled to 300 ppi above 450 ppi. Lossless graphics and masked images keep their samples and resolution in print mode. Both modes drop thumbnails, merge duplicate resources, drop unused objects and use compressed object streams. Images past the decode budget stay as they are and are counted in images_refused; streams only being converted from LZW to Flate remain LZW past the budget and are not counted. If the copy would not be smaller, nothing is written and written is false. A smaller copy that cannot be reopened with its pages is refused and nothing is written, as doc_save refuses one. The open document is unchanged.")
            .cmd("optimize.reduce")
            .with(schema(json!({ "doc": doc(), "path": { "type": "string" }, "quality": { "type": "string", "enum": ["screen", "print"] } }), &["doc", "path"])),
        t("doc_initial_view", "Initial view", "Read or change how the document opens (Document Properties ▸ Initial View) and its reading options: navigation (page, bookmarks, pages, attachments, layers), layout (default, single, continuous, two_up, two_up_continuous, two_up_cover, two_up_continuous_cover), magnification (default, actual, fit_page, fit_width, fit_height, fit_visible, or a percentage), page, window options (fit_window, center_window, full_screen, display_title), interface options (hide_menubar, hide_toolbar, hide_window_ui), language and binding (left, right). Only the given ones change; returns the result. Undoable.").with(schema(
            json!({
                "doc": doc(),
                "navigation": { "type": "string", "enum": ["page", "bookmarks", "pages", "attachments", "layers"] },
                "layout": { "type": "string", "enum": ["default", "single", "continuous", "two_up", "two_up_continuous", "two_up_cover", "two_up_continuous_cover"] },
                "magnification": {},
                "page": { "type": "integer", "minimum": 1 },
                "fit_window": { "type": "boolean" },
                "center_window": { "type": "boolean" },
                "full_screen": { "type": "boolean" },
                "display_title": { "type": "boolean" },
                "hide_menubar": { "type": "boolean" },
                "hide_toolbar": { "type": "boolean" },
                "hide_window_ui": { "type": "boolean" },
                "language": { "type": "string" },
                "binding": { "type": "string", "enum": ["left", "right"] },
            }),
            &["doc"],
        )),
        t("doc_print_presets", "Print dialog presets", "Read or change what the Print dialog starts with for this document (Document Properties ▸ Advanced ▸ Print Dialog Presets, ISO 32000-2 Table 147, in the catalog's /ViewerPreferences): scaling (default, none), duplex (default, simplex, flip_short_edge, flip_long_edge), pick_tray_by_size (true, false, or \"default\" for no entry: with no entry the viewer decides, which is not the same as false), copies (2 to 5, the values Table 147 lists, or \"default\" for no entry) and page_ranges (1-based [first, last] pairs such as [[1, 3], [7, 7]], at most 256, each inside the document; [] for no entry). Only the given ones change, and \"default\" removes the entry. A page range already stored past the last page is accepted when it is sent back unchanged; a different one must lie inside the document. Returns the presets and `unreadable`, the settings whose stored entry is not a value accepted here (a stored /NumCopies of 1, a name or type the specification does not allow, a range array that is odd, over 256 pairs, with a non-integer, a page below 1 or a first page after its last), or `viewer_preferences` when it is not a dictionary: each is read as no entry and left as it is unless another value is asked for. A null or dangling /ViewerPreferences counts as absent. Nothing is written when a value is refused, or when /ViewerPreferences is not a dictionary. The app's Print dialog starts from them (copies, page range, no scaling, duplex), and so does doc_print with use_presets. Needs permission to modify the document. One undo step.").with(schema(
            json!({
                "doc": doc(),
                "scaling": { "type": "string", "enum": ["default", "none"] },
                "duplex": { "type": "string", "enum": ["default", "simplex", "flip_short_edge", "flip_long_edge"] },
                "pick_tray_by_size": { "oneOf": [{ "type": "boolean" }, { "type": "string", "enum": ["default"] }] },
                "copies": { "oneOf": [{ "type": "integer", "minimum": 2, "maximum": 5 }, { "type": "string", "enum": ["default"] }] },
                "page_ranges": { "type": "array", "maxItems": 256, "items": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2 } },
            }),
            &["doc"],
        )),
        t("doc_base_url", "Base URL for relative links", "Read or change the document's base URL (the catalog's /URI dictionary, /Base entry, ISO 32000-2 Table 211), which a relative web address of a link is resolved against. `base` must start with http:// or https:// followed by a letter, a digit or [, in printable ASCII with no space, at most 8192 bytes, such as https://example.com/docs/; an empty string takes the base away. Leave `base` out to only read. The address is not parsed, so some that links cannot be resolved against are accepted (https://a:99999/): `links_use_it` says whether a relative address is resolved against the stored base, as link_list does. Returns `base` (null when there is none), `links_use_it` and `unreadable`: `base` when the stored /Base is there but is not a string of at most 8192 bytes of UTF-8, and `uri` when the catalog's /URI is neither a dictionary (a stream's dictionary counts) nor null, or is behind more than 128 references. A stored base that is unreadable is read as none and is left as it is unless another base is asked for. A stored base sent back as it is is accepted and changes nothing, even one that would be refused as a new value (ftp://...). Other entries of /URI are kept. Nothing is written when a different base is refused, or when /URI is not a dictionary (or is behind more than 128 references). Needs permission to modify the document. One undo step.").with(schema(
            json!({
                "doc": doc(),
                "base": { "type": "string", "maxLength": 8192 },
            }),
            &["doc"],
        )),
        t("role_map", "Structure tree role map", "Read or change one entry of the structure tree's role map (the /RoleMap dictionary of the catalog's /StructTreeRoot, ISO 32000-2 14.7.4.2), which the accessibility tools follow from a structure type a file made up to the type it maps to. Leave `role` and `maps_to` out to only read. Returns `role_map`: has_structure_tree, count (every entry), truncated (more than 256 entries, so only the first 256 are listed), entries (role; maps_to, null when the value is not a name; exact, false when a name is not valid UTF-8 or is over 127 bytes, so it is listed cut and cannot be asked for; loops, true when following the names from maps_to gets back to role within 64 steps) and unreadable (struct_tree_root, when /StructTreeRoot is there but is neither a dictionary (a stream's dictionary counts) nor null, is behind more than 33 references, or is the same object as the catalog, the /Pages node, a page or an inner /Pages node; role_map, the same for /RoleMap, which is also unreadable when it is a stream, whose keys are not roles, or is the same object as the tree root or the /ClassMap dictionary, and either is unreadable when the page tree has over 1000000 nodes or 2000000 /Kids entries and so could not be checked). Give `role` and `maps_to` together to map role to maps_to; an empty maps_to takes the entry away. A name is 1 to 127 bytes with no NUL byte (this tool's limit). The tool does not check that the role is used by the tree, that maps_to is a standard type, or that role is not itself a standard type. Nothing is written when a name is not of that form (for a removal, when role is not stored and is not of that form; a stored key can be taken away whatever it is), when role would map to itself or to a name whose entries lead back to role within 64 steps (this tool's rule, not the file format's; a loop longer than 64 steps is not seen), when the document has no structure tree, or when /StructTreeRoot or /RoleMap is unreadable as above: such a value is never replaced. Asking for what is stored (the same name, or taking away an entry that is not there) changes nothing and adds no undo step, even a stored entry that would be refused as a new one. Other entries are kept and an emptied role map goes. A stored value that is not a name is replaced by a name asked for. Only the catalog, the /Pages node, a node under it (found by walking /Kids from the /Pages node), the tree root, the /ClassMap dictionary and a stream are guarded: a /RoleMap that is any other dictionary (a page that is in no /Kids list, the /ParentTree, an attribute object, the document information dictionary, an annotation) is read and changed as a role map, so mapping or removing a key in one of those would change that object. Needs permission to modify the document. One undo step.").cmd("a11y.role_map").with(schema(
            json!({
                "doc": doc(),
                "role": { "type": "string", "minLength": 1, "maxLength": 127 },
                "maps_to": { "type": "string", "maxLength": 127 },
            }),
            &["doc"],
        )),
        t("class_map", "Structure tree class map", "Read the structure tree's class map (the /ClassMap dictionary of the catalog's /StructTreeRoot, ISO 32000-2 14.7.5.4), which maps a class name to an attribute object or to an array of them, and take one entry away by its class name. Leave `remove` out to only read. Returns `class_map`: has_structure_tree, count (every entry), truncated (more than 256 entries, so only the first 256 are listed), entries (class; kind, dictionary, stream, array, or other for anything else including a null or a reference that ends in nothing, after references; items, 1 for a dictionary or a stream, the length of an array, 0 for other; owners, the /O name of the first 16 attribute objects, null for an item that is not a dictionary or a stream or has no /O that is a name; exact, false when the class or a listed owner is not valid UTF-8 or is over 127 bytes, so it is listed cut; a class over 127 bytes can be removed only by its full name, and one that is not valid UTF-8 cannot be removed at all) and unreadable (struct_tree_root, when /StructTreeRoot is there but is neither a dictionary (a stream's dictionary counts) nor null, is behind more than 33 references, or is the same object as the catalog, the /Pages node, a page or an inner /Pages node; class_map, the same for /ClassMap, which is also unreadable when it is a stream, whose keys are not classes, or is the same object as the tree root or the /RoleMap dictionary, and either is unreadable when the page tree has over 1000000 nodes or 2000000 /Kids entries and so could not be checked). With `remove` the result also has `removed`: true when the entry named was stored and is gone, false when nothing was stored under that exact name (any string is looked up as it is, so a stored empty or over-long key can be taken away) or the class map is absent or unreadable, which changes nothing, writes nothing and adds no undo step. Other entries are kept, an indirect attribute object an entry pointed at is left where it is (a direct one goes with the entry), and an emptied class map goes. Only the catalog, the /Pages node, a node under it (found by walking /Kids from the /Pages node), the tree root, the /RoleMap dictionary and a stream are guarded: a /ClassMap that is any other dictionary (a page that is in no /Kids list, the /ParentTree, an attribute object, the document information dictionary, an annotation) is read and changed as a class map, so removing a key from one of those would change that object. This tool does not add or change a class or an attribute object, and does not check which structure elements name the class in /C. Needs permission to modify the document. One undo step.").cmd("a11y.class_map").with(schema(
            json!({
                "doc": doc(),
                "remove": { "type": "string" },
            }),
            &["doc"],
        )),
        t("article_threads", "Article threads", "Read the document's article threads (the catalog's /Threads array, ISO 32000-2 12.4.3), and take one away by its position. Leave `remove` out to only read. Returns `article_threads`: count (every entry), truncated (more than 256 entries, so only the first 256 are listed), threads (index, the position from 0 that `remove` takes; title, the /Title string of the thread's /I dictionary cut at 127 characters, null when there is none; title_exact, false when it was cut; beads, how many beads are reached from the thread's /F along /N, at most 4096, 0 when /F is not a reference to a dictionary or the entry is not a dictionary; beads_capped, true when the walk stopped at 4096; closed, true when the last bead's /N leads back to /F) and unreadable (`threads` when /Threads is there but is neither an array nor null, or is behind more than 33 references; then nothing is listed and nothing is written). A bead's page and rectangle are not read. With `remove` the result also has `removed`: true when there was an entry at that position and it is gone, false when there was none or /Threads is absent or unreadable, which changes nothing, writes nothing and adds no undo step. A removal takes the entry out of /Threads only and keeps the other entries in order, and an emptied /Threads goes (an indirect one is taken out of the catalog and its object is left in the file). The thread's dictionary, its beads and the /B arrays of the pages that list the beads are not changed, and an array that is also used by another object is changed for that object too. This tool does not add a thread or a bead or change a title. Needs permission to modify the document. One undo step.").with(schema(
            json!({
                "doc": doc(),
                "remove": { "type": "integer", "minimum": 0 },
            }),
            &["doc"],
        )),
        t("reference_xobjects", "Reference XObjects", "Read the form XObjects of the document that have a /Ref dictionary, the reference XObjects of ISO 32000-2 8.10.4 (used by PDF/X-5g and PDF/X-5pg), whose own content is a proxy for a page of another PDF file, and take the /Ref away from one by its position. Leave `remove` out to only read. The file is scanned by object number, not through the pages, so a reference XObject that no page uses is listed too. A form counts when it is a stream whose /Subtype is the name Form (read as written, not through a reference) and whose /Ref is a dictionary after references. The scan (`Document::scan_objects`, which leaves the editing cache alone) pays for every object it reads from one allowance of 2000000 reads (one for each object scanned and one for each object a reference leads through, 33 at most for a chain of references), and when it is spent the scan stops and what it found stays. Returns `reference_xobjects`: count (how many were found, listed or not), truncated (more than 256 were found, so only the first 256 are listed), capped (the allowance was spent, so count is a lower bound and the objects after the stop were not looked at) and items, in object-number order: index (the position from 0 that `remove` takes), object (the form's \"number generation\"), file (the /UF string of /Ref's /F file specification, else its /F string, or /F itself when it is a string, decoded as a PDF text string and cut at 127 characters, null when there is none), page_index (/Page when it is an integer, otherwise null), page_label (/Page when it is a string, cut at 127 characters, otherwise null), has_id (/ID is an array, after references, of exactly two direct strings), removable (false when the form is the catalog, the /Pages node or a node under it, found by object number by walking /Kids from the /Pages node, or when that walk was cut short; `remove` refuses such a form) and exact (false when file or page_label was cut). With `remove` the result also has `removed`: true when an item was listed at that position and its /Ref is gone, false when none was listed there (a position of 256 or more is never listed), which changes nothing, writes nothing and adds no undo step. A listed form that is not removable is refused with an error, and nothing is written. A removal takes /Ref out of the form's dictionary and keeps the form's content and its other entries, so the form is an ordinary form that draws its own content; an indirect /Ref dictionary is left in the file. This tool does not open the referenced file, draw its page, or add or change a reference. `remove` is an integer from 0 up to 9223372036854775807, which is as far as an integer argument goes. Needs permission to modify the document. One undo step.").cmd("standards.reference_xobjects").with(schema(
            json!({
                "doc": doc(),
                "remove": { "type": "integer", "minimum": 0 },
            }),
            &["doc"],
        )),
        t("screen_actions", "Screen annotation media actions", "Read and remove the media action of the screen annotations of the document: the dictionaries whose /Subtype is Screen (ISO 32000-2 screen annotations, the area of a page where a rendition plays), whose /A is the sound, movie, rendition or rich-media action (/S Sound, Movie, Rendition or RichMediaExecute, compared byte for byte) that starts a clip and, for a rendition's /JS, can carry a script. There is no set: this tool never writes an action, a clip or a script, nothing is played or run, and the rendition a rendition action names is not read. Leave `remove` out to only read. `remove` is a position from 0 in the listing; it takes /A out of that annotation with its /Next chain (the chain goes with the action) when /S is one of the four names, and changes nothing (changed false, no write, no undo step) when the annotation has another kind of action, an /S that is not a direct name, no action or a null one, or when nothing is listed at that position. Its /AA, appearance, /MK, the page's /Annots and the objects the action pointed at are left as they are, and an indirect /A dictionary stays in the file unreferenced. One undo step that needs permission to modify the document; a PDF/A file is not checked (PDF/A does not allow sound, movie or rendition actions). An object that is the catalog, the /Pages node or a node under it (found by number) is refused, and so is a removal when the page-tree walk was cut short. The file is scanned by object number, not through the pages, so a screen annotation that no page lists is listed too, and one written as a direct dictionary inside another object is not. The scan pays for every object it scans and every object a reference behind /A leads through (33 at most for each annotation) from one allowance of 2000000 reads, charged before each is made, and when it is spent the scan stops and what it found stays. Returns `screen_actions`: count (found, listed or not), truncated (more than 256 were found, so only the first 256 are listed), capped (the allowance was spent, so count is a lower bound) and items in object-number order: index, object (\"number generation\"), has_entry (/A is not null), present (/A is a dictionary after references), action (/S when it is a direct name, cut at 127 bytes, null otherwise), exact (false when action was cut at 127 bytes or is not valid UTF-8), kind (sound, movie, rendition or rich_media_execute, null for any other action), has_script (a rendition action has a /JS that is not null; it is not read), has_next (the action has a /Next that is not null), has_additional_actions (the annotation has an /AA that is not null) and removable (false when the object is the catalog, the /Pages node or a node under it, found by number, or the page-tree walk was cut short; a removal of it is refused; removable says nothing about the action, and a removal of an annotation whose kind is null still changes nothing). A removal is also refused when the scan cannot reach the position within its allowance of reads. With `remove` it also returns changed and, when true, removed (action, kind, next: whether a /Next chain went with it).")
            .cmd("edit.media_actions")
            .with(schema(
                json!({
                    "doc": doc(),
                    "remove": { "type": "integer", "minimum": 0 },
                }),
                &["doc"],
            )),
        t("portfolio_collection", "Portfolio collection", "Read the document's portfolio collection, the catalog's /Collection dictionary that makes a PDF open as a portfolio of its embedded files (ISO 32000-2 7.11.6 and 12.3.5), and, with `remove` true, take it out of the catalog, which makes the file an ordinary PDF whose embedded files are its attachments. `remove` false or left out only reads. Every read is charged before it is made against one allowance of 100000 reads (references are followed as a chain of at most 33 reads, and each /Schema entry looked at costs one more); the catalog's own read is not charged; when the allowance is spent the read stops and `capped` is true, and a column whose reads were not all paid for is not listed. Returns `collection`: present (the entry is a dictionary after references), has_entry (the catalog has a /Collection entry that is not null, which is what `remove` takes out), view (/View, a name written in the dictionary and not through a reference, cut at 127 bytes, D, T, H or C as the specification has it, null when there is none), initial_document (/D when it is a string written in the dictionary, cut at 127 characters, null when there is none), initial_document_cut (true when /D was cut), count (the entries of /Schema other than /Type), truncated (more than 256, so only the first 256 are listed), capped, and fields in file order: key (cut at 127 bytes), is_field (the entry is a dictionary after references; when false the rest is null or default), name (/N, a string after references, cut at 127 characters), subtype (/Subtype, a name written in the field), order (/O, an integer written in the field), visible (/V when a boolean is written in the field, true when there is none), editable (/E likewise, false when there is none) and exact (false when key or name was cut, or the key is not valid UTF-8). With `remove` true the result also has `removed`: true when the catalog had the entry and it is gone, false when it had none, which changes nothing, writes nothing and adds no undo step. A removal changes only the catalog: an indirect /Collection dictionary is left in the file unreferenced, and the embedded files, /Names and the pages are untouched. This tool does not add a collection or change a column, does not read /Sort, /Folders or a file specification's /CI, and does not extract files. Needs permission to modify the document. One undo step.").with(schema(
            json!({
                "doc": doc(),
                "remove": { "type": "boolean" },
            }),
            &["doc"],
        )),
        t("form_field_signer", "Form field signer", "Read, set or clear which signing-plan recipient a form field is meant for. `field` is the field's name (form_fields; a name two fields share is refused, for a read too). Leave `signer` out to only read; give an email address to set it; give an empty string or null to clear it (an explicit null clears, it is not the same as leaving the argument out). The signer is a LABEL stored in the file, in a private key of the field's own dictionary (/PdfCraftSigner, a text string): it does NOT restrict who can fill or sign the field, nothing is sent and nobody is notified, and other PDF readers ignore it. The address is checked by the signing plan's own rules (one @, no spaces, a dot in the domain, at most 254 bytes). When a signing plan exists beside the document's file (signing_plan_set; looked up from the document's own path), a set must name a recipient of that plan whose role is signer or approver: an address that is not in the plan and a viewer are refused, and the label is written with the plan's spelling of the address (addresses are compared without regard to case). When there is no plan beside the document (or the document has no path), a well-formed address is accepted and the result says plainly that it was not checked against a plan (plan.state is none or not_checked); a plan file that cannot be read refuses a set. A set or clear is one undo step that needs permission to modify the document, and a refused call writes nothing and adds no undo step; setting the label a field already has, or clearing a field with none, changes nothing (changed false). A signature field that holds a signature is refused for a write. A write to ANY field, a clear included, also counts as a change to the form after the document was signed, so it is refused when a signature already in the file would be made worse by it (a certification that allows no changes, or a signature whose lock names the field or all fields): the document is judged again by the validator with the label in, and the write is rolled back with a sentence naming the signature if any signature's status fell or it now has changes it forbids; the sentence names the cause (a certification that allows no changes, a lock that covers this field, a status that fell, or changes that could no longer be checked); a signature that allows form filling (an approval signature, or a certification at level 2 or 3) does not stop it, and a signature that already had changes it forbids before the label passes, since the label does not make its verdict worse. The same rule is not applied to signatures made later: check sign_list after labelling a document that will be signed. The label is read from the field's own dictionary only, not from a parent or a widget kid, and it lives in the PDF while the signing plan lives in its own file beside it, so the two are kept in step by hand (form_signer_report lists where they differ); this differs from docs/esign-design.md, which puts the assignment on the widget and in the plan. The address is stored in the PDF and travels with every copy of the file; the private-data category of doc_remove_hidden (and so Sanitize document, which removes every category) takes the label out of every field and widget dictionary, and counts each dictionary that held one in private-data; removing other categories alone (for example comments) leaves it. A signed document is refused for that removal as for any other, because it needs a full rewrite. The result has the field, its kind, whether it is a signature field (signature_field), the signer (null when none; control, zero-width and direction-changing characters are taken out of it and signer_cleaned says so; well_formed says whether the stored text is a well-formed address; not_text says the key is there but is not a string; empty_label says the key holds an empty string, which counts as no label and which a clear takes out), in_plan (null when no plan was checked), settable (which does not look at the document's permissions: a set is refused without permission to modify the document), plan and a note. form_signer_report lists every field with its signer.").with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string" },
                "signer": { "type": ["string", "null"], "description": "An email address to assign, or an empty string or null to clear. Leave out to only read." },
            }),
            &["doc", "field"],
        )),
        t("form_signer_report", "Form signer report", "List every form field of the open document with the signing-plan recipient it is meant for (the label of form_field_signer), the fields with none (and how many of those are signature fields: unassigned_signature_fields), labels that name an address that is not a recipient of the signing plan beside the document (signers_not_in_plan), and plan recipients that have no field (plan_recipients_without_fields, each with whether the recipient has a turn: viewers need none). The plan is looked up beside the document's own file; with none there, or no path, the plan parts are empty and plan.state says none or not_checked; a plan file that cannot be read, or that the read root refuses, does not fail the report: plan.state is error and the plan parts are empty. It reads only: nothing is written. The address is stored in the PDF and travels with every copy of the file. A label that is an empty string is no label (the field is unassigned). Signers are shown with control, zero-width and direction-changing characters taken out (signer_cleaned) and well_formed says whether the stored text is a well-formed address. The signer is a LABEL stored in the file: it does NOT restrict who can fill or sign a field, nothing is sent and nobody is notified, and other PDF readers ignore it. Each of assigned, unassigned, unreadable (a label that is not a string), signers_not_in_plan and plan_recipients_without_fields lists at most 500 rows (the counts, including signers_not_in_plan_count and plan_recipients_without_fields_count, cover all; truncated says some were left out); a field name two fields share is marked (name_shared_by_fields), and form_field_signer refuses such a name. Fields are those the form reader found, under its own limits.").ro().with(schema(
            json!({ "doc": doc() }),
            &["doc"],
        )),
        t("signature_field_lock", "Signature field lock", "Read, set or remove the lock of a signature field: its /Lock dictionary (ISO 32000-2 12.7.5.5), which names the form fields that become read-only once the field is signed. `field` is the signature field's name (form_fields). Leave out `action`, `fields` and `remove` to only read. `action` all locks every field of the form, include only the fields in `fields`, exclude every field but those; `fields` (1 to 256 fully qualified names, each at most 127 characters, none twice, each the name of a field of the form or of a field above others, which then covers the ones below it) is required for include and exclude and refused for all. A set replaces the field's /Lock with a new direct dictionary (a /P entry of the old one is not kept) and `remove` true takes /Lock out; each is one undo step that needs permission to modify the document. A field that holds a signature (its /V is not null) is refused, because a signed field's lock is read from the signed revision, and so is an object that is the catalog, the page tree or a page; `settable` in the result says whether the field can be edited. A removal of a lock the field does not have changes nothing (changed false). The tool does not check whether the document already has signatures that the new lock or a change to this field would invalidate (a signature that locks this field, or a certification, can turn invalid); check sign_list afterwards. Setting it signs nothing (signing is sign_document); once the field is signed, an edit that would change a locked field's value is refused. The read lists the strings among the first 256 entries of /Fields (count says how many entries there are, truncated that more were not looked at, not_names how many of the 256 are not strings, action is cut at 127 bytes, exact false when action or a name was cut at 127 or is not valid UTF-8); every read of the field's own is charged before it is made against one allowance of 10000 reads (references are followed as a chain of at most 33 reads, and each /Fields entry looked at costs one more), and the walk of the page tree that finds the structural objects has its own allowance, its first read, of the catalog, not charged. The form's field list is read by the form reader under its own limits. A name that two fields share is refused, for a read too. signature_seed_values reads, sets and removes the seed values of a signature field.").with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string" },
                "action": { "type": "string", "enum": ["all", "include", "exclude"] },
                "fields": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 256 },
                "remove": { "type": "boolean" },
            }),
            &["doc", "field"],
        )),
        t("signature_seed_values", "Signature field seed values", "Read, set or remove the seed values of a signature field: its /SV dictionary (ISO 32000-2, signature fields), which tells whoever signs what the field's author wants: the reasons to pick from, the signature formats and digest algorithms allowed, and whether revocation information must be embedded. `field` is the signature field's name (form_fields). Leave out every other argument to only read. A set takes one or more of `reasons` (1 to 16 text strings, each 1 to 127 characters, none twice), `sub_filters` (1 to 4 names from adbe.pkcs7.detached, adbe.pkcs7.sha1, adbe.x509.rsa_sha1, ETSI.CAdES.detached, compared byte for byte, none twice), `digest_methods` (1 to 3 names from SHA256, SHA384, SHA512, none twice) and `add_rev_info` (a boolean; true is refused when sub_filters is given and holds neither adbe.pkcs7.detached nor adbe.pkcs7.sha1, and the CAdES name is not assumed to allow it), and `required`, the entries among sub_filter, reasons, add_rev_info and digest_method that are required of the signer and not only suggested (each must be given in the same call, none twice; they are the bits of /Ff, which is left out when none is required). An empty array is refused (leave the argument out). A set replaces the field's /SV with a new direct dictionary (/Type /SV) that holds only those; `remove` true takes /SV out. Each is one undo step that needs permission to modify the document. A set is refused while the field's /SV has entries this does not write (/Filter, /V, /Cert, /MDP, /TimeStamp, /LegalAttestation, /LockDocument, /AppearanceFilter or any other key, counted in other_entries): remove them first, which drops those too. A field that holds a signature (its /V is not null) is refused, and so is an object that is the catalog, the page tree or a page; `settable` says whether the field can be edited. A removal of seed values the field does not have changes nothing (changed false). The tool does not check whether the document already has signatures that a change to this field would invalidate (a certification, or a signature that locks this field, can make the validator flag a change after signing); check sign_list afterwards. This does not apply them: sign_document and the validator do not read /SV, so a signature made or checked here is not held to them, and PDF/A conformance is not checked. The read returns seed_values: has_entry (/SV is there and not null), present (it is a dictionary after references), flags (/Ff when an integer), required (the entries whose bit is set in flags), reasons, sub_filters and digest_methods (each: items, the strings or names among the first 16 entries, in file order, strings cut at 127 characters and names at 127 bytes, any name listed and not only the ones a set accepts; count, how many entries the array has; truncated, it has more than 16 so the rest were not looked at; skipped, entries among the first 16 that are not of the right kind), add_rev_info (when a boolean), other_entries (keys of /SV other than /Type, /Ff and the four entries above, whatever their value), exact (false when a listed reason was cut at 127 characters or a name was cut at 127 bytes or is not valid UTF-8; a reason with bad text is shown as it decodes and not detected), signed (the field's /V is not null), settable and capped (the allowance of reads was spent, so what follows was not read). `signed` reads /V from the field's own dictionary only (a /V inherited from a parent is not counted). Every read of the field's own is charged before it is made against one allowance of 10000 reads (references are followed as a chain of at most 33 reads, and each list entry looked at costs one more), and the walk of the page tree that finds the structural objects has its own allowance, its first read, of the catalog, not charged. The form's field list is read by the form reader under its own limits. A name that two fields share is refused, for a read too. signature_field_lock reads, sets and removes the lock of a signature field.").with(schema(
            json!({
                "doc": doc(),
                "field": { "type": "string" },
                "reasons": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 16 },
                "sub_filters": { "type": "array", "items": { "type": "string", "enum": ["adbe.pkcs7.detached", "adbe.pkcs7.sha1", "adbe.x509.rsa_sha1", "ETSI.CAdES.detached"] }, "minItems": 1, "maxItems": 4 },
                "digest_methods": { "type": "array", "items": { "type": "string", "enum": ["SHA256", "SHA384", "SHA512"] }, "minItems": 1, "maxItems": 3 },
                "add_rev_info": { "type": "boolean" },
                "required": { "type": "array", "items": { "type": "string", "enum": ["sub_filter", "reasons", "add_rev_info", "digest_method"] }, "minItems": 1, "maxItems": 4 },
                "remove": { "type": "boolean" },
            }),
            &["doc", "field"],
        )),
        t("named_destinations", "Named destinations", "Read the document's named destinations, the names a link or an action can go to (ISO 32000-2 12.3.2.4), and take one away by its position. Leave `remove` out to only read. They are read from the /Dests name tree under the catalog's /Names (at most 1024 nodes, 16 levels and 100000 kids and pairs scanned; a node is a direct dictionary or one reference away, and a node object or an array object that several nodes name is read once, judged by the first reference only; the dictionary has its own allowance of 100000 entries) and then from the catalog's /Dests dictionary of PDF 1.1 files. Returns `named_destinations`: truncated (more than 256 names, so only the first 256 are listed), tree_capped (the walk of the tree was cut: 1024 nodes were entered and another was due, a node at level 16 had a kid, or 100000 kids and pairs were scanned and another remained; the dictionary is still read), destinations (index, the position from 0 in the listing that `remove` takes; source, `names` for the tree and `dests` for the dictionary; name, cut at 127 characters, a tree key decoded as a PDF text string and a dictionary key read as UTF-8 when it is and otherwise one character for each byte; name_exact, false when it was cut; page, the 1-based page the destination goes to when its first element is a reference to a page of this document, otherwise null; view, the second element when it is a name of at most 16 bytes, such as XYZ or Fit, otherwise null; removable, whether `remove` can take it away) and unreadable (`names` when the catalog's /Names or its /Dests is there but is neither a dictionary nor null, or the tree root is the catalog, the catalog's /Names dictionary (by its first reference), the /Pages node, a node under it or a page, and `dests` likewise for the catalog's /Dests; those are not listed and not changed. Any other dictionary is not guarded: a /Dests that is the catalog's /AcroForm, /Outlines or /Info, or the tree root object itself, is read, and a name in it can be removed). A destination is read as an array or as a dictionary whose /D is one. A tree key that is not a direct string is skipped, as is an odd last item of a /Names array. With `remove` the result also has `removed`: true when there was a name at that position and it is gone, false when there was none, which changes nothing, writes nothing and adds no undo step. A name that is not removable (its leaf is a direct dictionary, or its /Names array is an object of its own) is refused and nothing is changed. A removal takes the name's pair out of its leaf, or its key out of the dictionary, and keeps the others in order; an emptied leaf or dictionary stays. The page, the links that use the name and every /Limits are not changed, so a leaf that lost its first or last name still claims it and a lookup of it then finds nothing; the tree then no longer conforms to ISO 32000-2 7.9.6, which gives a node's /Limits as its least and greatest keys. This tool does not add a name or change a target. Needs permission to modify the document. One undo step.").with(schema(
            json!({
                "doc": doc(),
                "remove": { "type": "integer", "minimum": 0 },
            }),
            &["doc"],
        )),
        t("doc_audit_space", "Audit space usage", "How many bytes each kind of content takes and its share of the file (PDF Optimizer ▸ Audit space usage): images, content streams, fonts, forms, comments, structure, bookmarks, … and document overhead.")
            .ro()
            .cmd("optimize.advanced")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("text_lines", "List text lines", "The lines of existing text on a page (Edit a PDF ▸ Edit text): number, text, box (top-left-origin points), font and size. Use the number with text_edit.")
            .ro()
            .cmd("edit.edit_text")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 } }), &["doc", "page"])),
        t("image_hit", "Hit test page artwork", "List image/Form numbers whose placement and all clipping paths contain point [x,y] in top-left-origin points. Bezier curves, even-odd/nonzero fill and holes are respected; a picture with transparency (soft mask, /Mask, stencil) counts only where it shows. Read only.")
            .ro()
            .cmd("edit.edit_text")
            .with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},"point":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2}}), &["doc","page","point"])),
        t("page_images", "List page images", "The raster images and grouped Form artwork a page draws (Edit a PDF): number, full placement rect and visible_rect after page/path clipping (top-left-origin points; null if fully hidden), kind (image/form), pixel size ([0,0] for forms), resource name and opacity (the fill opacity, 0 to 1, the page's graphics states draw it at; soft masks and transparency groups around it are not counted). Forms include nested graphics and are edited as a whole. Numbers count forms and images together in drawing order, so a page with forms numbers its images differently than before forms were listed: always take numbers from a fresh page_images call.")
            .ro()
            .cmd("edit.edit_text")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 } }), &["doc", "page"])),
        t("image_edit", "Edit an image", "Change one of a page's images (number from page_images): action move (rect: new full placement box in top-left-origin points, based on page_images.rect), crop (rect: the part to keep, top-left-origin points; the pixels stay in place and page_images.visible_rect shows the result; a later move carries the crop along), remove_crop (remove a crop created by PdfCraft while preserving clipping paths from the original document), rotate (quarters clockwise, default 1), rotate_by (degrees: any angle clockwise about the visible centre; the box in page_images then becomes the turned image's bounding box), transform (matrix: 6 numbers [a, b, c, d, e, f] in top-left-origin points, applied after the current placement so a point (x, y) of the image moves to (a·x + c·y + e, b·x + d·y + f); finite, with a·d − b·c not 0; the box in page_images becomes the transformed image's bounding box), flip_horizontal (reflect left/right on the displayed page), flip_vertical (reflect top/bottom on the displayed page; both flip actions follow the page rotation), replace (path: an image file, drawn in the same place), delete, opacity (opacity: 0 transparent to 1 opaque; Form artwork applies it to each thing it draws, so where a form without a transparency group overlaps its own shapes the overlap shows darker; setting it again replaces the value, setting the value already in effect is refused, and page_images.opacity reports it), ungroup (Form artwork only: its content is drawn in place, so its text becomes editable with text_paragraphs/text_edit and its pictures separate; refused for knockout groups and for transparency groups that blend inside, are drawn translucent or blend in a colour space other than the page's, which would composite differently, and for forms whose /DefaultGray, /DefaultRGB or /DefaultCMYK the page doesn't share, which would stop remapping their colours), or arrange: bring_to_front, send_to_back, bring_forward, send_backward (reorder stacking order among content on the page; errors when the image is already at the requested limit; arranging an added image converts it into an ordinary page image). Undoable. The selected image crop transforms with its pixels, isolating shared path scopes while retaining neighboring painting. Text-outline clips return a clear error. Rotation/flip use the visible centre. Form artwork supports move/resize/rotate/flip/delete as a group; replace and image_save only support raster images.")
            .cmd("edit.edit_text")
            .with(schema(
                json!({
                    "doc": doc(),
                    "page": { "type": "integer", "minimum": 1 },
                    "image": { "type": "integer", "minimum": 1 },
                    "action": { "type": "string", "enum": ["move", "crop", "rotate", "rotate_by", "transform", "flip_horizontal", "flip_vertical", "replace", "delete", "bring_to_front", "send_to_back", "bring_forward", "send_backward", "remove_crop", "ungroup", "opacity"] },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "rect": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 },
                    "quarters": { "type": "integer" },
                    "degrees": { "type": "number" },
                    "matrix": { "type": "array", "items": { "type": "number" }, "minItems": 6, "maxItems": 6 },
                    "path": { "type": "string" },
                }),
                &["doc", "page", "image", "action"],
            )),
        t("image_save", "Save image as", "Write one of a page's raster images (number from page_images; forms are refused) to path: JPEG images unchanged, others as PNG (the extension is added when missing).")
            .destructive()
            .cmd("edit.edit_text")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "image": { "type": "integer", "minimum": 1 }, "path": { "type": "string" } }), &["doc", "page", "image", "path"])),
        t("text_font_files", "List installed document fonts", "Discover openly licensed, embeddable TrueType/OpenType files on request. Optional directories (at most 16) restrict the scan; with --root, only that root is scanned by default and supplied folders must stay inside it. The scan skips symlinks, collections and invalid/licence-restricted fonts, with depth, entry and byte budgets. Select a returned path with text_font_import.")
            .ro().cmd("edit.edit_text")
            .with(schema(json!({"directories":{"type":"array","items":{"type":"string"},"maxItems":16}}), &[])),
        t("text_font_import", "Load document font", "Load an explicitly selected, openly licensed full TrueType/OpenType face into a page. The program's family, embedding permissions and licence declaration are validated. Completes source subsets of the same face without replacing existing glyphs. Returns a font resource usable with text_edit.font_resource. Undoable; respects root confinement. No system-interface fallback is exported.")
            .cmd("edit.edit_text")
            .with(schema(json!({"doc":doc(), "page":{"type":"integer","minimum":1}, "path":{"type":"string"}}), &["doc","page","path"])),
        t("text_fonts", "List document fonts", "List validated embedded source faces and approved full preview faces for a page. Full registered resources and bundled choices can be selected by text_edit.font_resource. builtin:thai explicitly replaces a paragraph or range with the bundled Noto Sans Thai; a build without that face never lists it and text_edit refuses it there (a page whose fonts fill the listing budget may also omit it, but text_edit still accepts it). preview_only faces cannot be selected.")
            .ro().cmd("edit.edit_text")
            .with(schema(json!({"doc":doc(), "page":{"type":"integer","minimum":1}}), &["doc","page"])),
        t("text_prepare", "Prepare grouped text", "Make existing text inside supported Form XObjects directly editable on one page. Replaces placements with their original operators and resources, preserving position, clipping and other pages. Refuses unsafe transparency, tags or malformed content. Adds no text or cover boxes. Returns prepared_groups (placements made editable), repaired_fonts (damaged legacy Thai maps repaired) and refused_groups ('name: reason' for each group left as it was). Also repairs the page's own damaged legacy Thai maps, grouped or not. Fails when the page has nothing to prepare or repair. Undoable; list text_paragraphs again afterwards.")
            .cmd("edit.edit_text")
            .with(schema(json!({"doc":doc(), "page":{"type":"integer","minimum":1}}), &["doc","page"])),
        t("text_paragraphs", "List paragraphs", "The paragraphs on a page (adjacent source runs grouped into aligned visual rows, including mixed fonts, sizes and colours): number, text, editor_text (visual rows separated by newlines), rows and source line numbers, box (top-left-origin points), font and size, and clipping: true for text drawn as a clipping path, which text_edit refuses. Use the number with text_edit's paragraph: until you list the page again, a number names the paragraph listed here, even after edits regroup the page.")
            .ro()
            .cmd("edit.edit_text")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 } }), &["doc", "page"])),
        t("text_edit_layout", "Measure text draft", "Measure a paragraph draft using the same PDF rewrite as Apply, without changing the document. Returns source_rect, draft_rect (top-left-origin points), overflow, and the embedded sfnt source faces available to the inline editor. Text defaults to the unchanged paragraph. Optional size, width, font_resource and disjoint UTF-8 ranges preview formatting changes.")
            .ro()
            .cmd("edit.edit_text")
            .with(schema(json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "paragraph": { "type": "integer", "minimum": 1 }, "text": { "type": "string" }, "size": { "type": "number" }, "width": { "type": "number" }, "font_resource":{"type":"string"}, "ranges":{"type":"array","maxItems":1024,"items":{"type":"object"}} }), &["doc", "page", "paragraph"])),
        t("text_edit", "Edit text", "Replace the text of one paragraph (paragraph, from text_paragraphs: rewrapped to the paragraph's width with its line spacing) or one line (line, from text_lines) in place, keeping position, size and colour. For a mixed-style region, editor_text supplies visual row breaks; surviving text keeps its source-run styles and inserted text inherits the surrounding run. For a paragraph, also change its formatting: font (helvetica, times, courier) with bold/italic, size (points), color (#rrggbb), align (left, center, right, justify), underline, line_spacing (× size), char_spacing (points) and scale (horizontal, percent), or move it (dx, dy in points; up is +dy) and rewrap it to a new width (points); text may then be omitted. Its own font is reused when it can show every character and no font/weight change is requested; otherwise it uses a standard font matching the source style or, for text no standard font can show, real fallback outlines from PdfCraft's own faces, from the one that has every character: the craft-fonts Japanese faces (Mincho/Gothic matching the requested/source family and available weight) or, behind them, the bundled Inter face, which carries the Latin, Greek and Cyrillic letters they lack (Uzbek қ, Kazakh ә). The result shows the font used, and for a paragraph its text unless the document's security doesn't allow copying. For a line it shows the line's font and its index on the page as it is now, and the line's text only when it reads back as the typed text and the document's security allows copying. When an empty or whitespace-only edit removes the line, the result has no line field. Missing Japanese weights use Regular, not synthetic bold; the small web build has only Gothic Regular. Paragraph bold may be set without font to keep the source family. Text that no available font can show is refused. When the paragraph's own font (typically a subset holding only the letters the document used) lacks a letter of the new text and no complete face of the same family on the page has it, the missing letters (or, where the font can't be mixed with the stand-in, the whole paragraph) are drawn in the stand-in font and the result says so: warnings, substituted_fonts and missing_letters; pass substitute_fonts false (paragraphs) to refuse that instead, with an error naming the letters and leaving the document unchanged. A paragraph number is refused when an earlier edit merged that paragraph into a neighbour (list the page again); the result's stale_paragraphs names the numbers gone. Undoable.")
            .cmd("edit.edit_text")
            .with(schema(
                json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "line": { "type": "integer", "minimum": 1 },
                    "paragraph": { "type": "integer", "minimum": 1 },
                    "font_resource": { "type": "string", "description": "Paragraphs: source/full page resource or bundled document-font choice from text_fonts (builtin:thai selects the bundled Thai face); also accepts text_font_import resources." },
                    "substitute_fonts": { "type": "boolean", "description": "Paragraphs: default true, as before. false refuses the edit, leaving the document as it was, when the paragraph's own font lacks a letter of the new text (the error names the letters) instead of drawing the missing letters (or the paragraph) in a stand-in font." },
                    "ranges": { "type": "array", "maxItems": 1024, "items": { "type": "object", "properties": {"range":{"type":"array","items":{"type":"integer","minimum":0},"minItems":2,"maxItems":2},"font":{"type":"string","enum":["helvetica","times","courier"]},"bold":{"type":"boolean"},"italic":{"type":"boolean"},"font_resource":{"type":"string"},"size":{"type":"number","exclusiveMinimum":0},"color":{"type":"string"},"underline":{"type":"boolean"},"char_spacing":{"type":"number"},"scale":{"type":"number"},"rise":{"type":"number","description":"Text rise in points, positive up (superscript), negative down (subscript)."}},"required":["range"]}, "description":"Disjoint UTF-8 byte ranges in replacement text; unspecified source formatting survives." },
                    "text": { "type": "string" },
                    "list": { "type": "string", "enum": ["bulleted", "numbered", "lettered", "roman", "none"], "description": "Paragraph only: make the paragraph (or each line of text) list items with a bullet or a number before them, or take the markers off (none). Rows a wrap made are not items. text may be omitted. Each item then reads back as its own paragraph." },
                    "font": { "type": "string", "enum": ["helvetica", "times", "courier"] },
                    "bold": { "type": "boolean" },
                    "italic": { "type": "boolean" },
                    "size": { "type": "number", "exclusiveMinimum": 0 },
                    "color": { "type": "string", "description": "#rrggbb" },
                    "align": { "type": "string", "enum": ["left", "center", "right", "justify"] },
                    "aligns": { "type": "array", "maxItems": 4096, "items": { "type": "string", "enum": ["left", "center", "right", "justify", "inherit"] }, "description": "Each paragraph's (line's) own alignment, by index; inherit (or legacy null) follows align." },
                    "underline": { "type": "boolean" },
                    "line_spacing": { "type": "number", "description": "Multiple of the font size (1.2 is ordinary)." },
                    "paragraph_spacing": { "type": "number", "description": "Points between paragraphs (a line break in text starts one), beyond the line spacing; unset, half the size for a paragraph the page did not have (rows it had keep their space); 0 is none." },
                    "dx": { "type": "number", "description": "Paragraph only: move right by this many points (negative: left)." },
                    "dy": { "type": "number", "description": "Paragraph only: move up by this many points (negative: down)." },
                    "width": { "type": "number", "description": "Paragraph only: rewrap to this width in points (dragging the box's edge)." },
                    "char_spacing": { "type": "number", "description": "Points." },
                    "scale": { "type": "number", "description": "Horizontal scale in percent." } }),
                &["doc", "page"],
            )),
        t("text_script", "Superscript or subscript", "Format text ▸ Superscript or Subscript on one paragraph (paragraph, from text_paragraphs), or on range [start, end): UTF-8 byte offsets of its editor_text. By default (mode rise) the text keeps its characters and font and is drawn smaller (0.6 × the size around it) on a raised or lowered baseline (text rise Ts: +0.34 × that size for superscript, −0.18 for subscript; size_ratio, superscript_rise and subscript_drop change these), so Find, copy and extraction still read the plain characters; text whose every run is already in that script goes back to the baseline at the size around it, and a mixed selection takes the script. Mode characters instead converts the characters to their Unicode superscript or subscript forms (2 → ², 2 → ₂; the font must have those glyphs, and extracted text contains them); text already in that script goes back to plain characters. Characters Unicode has no such form for (q, a space) stay unchanged and do not determine the selection's script state. Mixed plain and target-script characters normalize to that script, then to plain text on the next call (H₂2 → H₂₂ → H22); use Undo to restore the exact prior text. Mathematical minus U+2212 has its own mapping; ASCII hyphen-minus stays unchanged. Refused when nothing would change, and in either mode on a paragraph with hidden text (rendering mode 3, an OCR layer) in any of its runs, which is left unchanged rather than drawn. The paragraph is then rewritten as text_edit rewrites it, with the same result fields. Undoable.")
            .cmd("edit.edit_text")
            .with(schema(
                json!({ "doc": doc(), "page": { "type": "integer", "minimum": 1 }, "paragraph": { "type": "integer", "minimum": 1 },
                    "script": { "type": "string", "enum": ["superscript", "subscript"] },
                    "mode": { "type": "string", "enum": ["rise", "characters"], "description": "rise (default): raise or lower the run, characters unchanged. characters: convert to the Unicode superscript or subscript forms." },
                    "size_ratio": { "type": "number", "exclusiveMinimum": 0, "maximum": 1, "description": "mode rise: the run's size as a share of the size around it (default 0.6). The PDF standard sets no value." },
                    "superscript_rise": { "type": "number", "minimum": 0, "maximum": 1, "description": "mode rise: how far a superscript is raised, as a share of the size around it (default 0.34); at least 0.01 to raise text as superscript (any value from 0 clears text already in superscript)." },
                    "subscript_drop": { "type": "number", "minimum": 0, "maximum": 1, "description": "mode rise: how far a subscript is lowered, as a share of the size around it (default 0.18); at least 0.01 to lower text as subscript (any value from 0 clears text already in subscript)." },
                    "range": { "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 2, "maxItems": 2, "description": "UTF-8 byte offsets [start, end) of the paragraph's editor_text; the whole paragraph when omitted." } }),
                &["doc", "page", "paragraph", "script"],
            )),
        t("doc_revisions", "List revisions", "List the document's saved revisions (oldest first): each incremental update is one. Returns revision number, where it ends in the file and its size, and which signatures sign exactly that revision.")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_linearization", "Linearization report", "Read-only report on the file as last opened or saved (unsaved edits are not in it): whether its first object is a linearization parameter dictionary (Fast Web View, ISO 32000-2 Annex F) and whether that still holds. Returns linearized, valid (linearized and every check passed), version, file_length, declared_length (/L), appended_bytes (bytes after /L: an incremental update saved since makes readers fall back to the ordinary file), first_page_object (/O), first_page_end (/E), page_count (/N), main_xref_offset (/T), first_page_number (/P), hint_streams ([{offset, length, object}]; object is the number of the `N G obj` header found at the offset, null when none is there, which makes the file not valid) and problems (one line each). It checks the parameter dictionary against the file's length and offsets and that each hint stream offset starts an object; it does not decode the hint tables or check the order of the objects. PdfCraft does not write linearized files.")
            .ro()
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_open_revision", "Open a revision", "Open saved revision `revision` (1 = the oldest) of a document as a new, unsaved document, to see the file as it was then.")
            .with(schema(json!({ "doc": doc(), "revision": { "type": "integer", "minimum": 1 } }), &["doc", "revision"])),
        t("doc_optimize", "Optimize PDF", "Write an optimized copy to `path` (Acrobat's PDF Optimizer). preset: standard (default; Reduce File Size's choices) or mobile (images to 96 ppi above 144, JPEG high quality); the options below change it. compatibility: retain (default; keeps the document's version, or 1.5 when object streams are written), 1.4, 1.5, 1.6, 1.7 or 2.0. merge_fragments (default true) first puts a page picture drawn as many stacked image strips (as some PDF printers write it) back together into one image, so it can be resampled (merged_images, fragments_merged). color / gray: { downsample, ppi, above_ppi, compression: jpeg|zip|retain, quality 1–100 } (defaults: downsample to 150 ppi above 225, JPEG 60). mono: { downsample, ppi, above_ppi, compression: ccitt_g4|jbig2|retain } for black-and-white images and image masks (default: averaged down to 300 ppi above 450 ppi, counted in images_resampled; stored losslessly as CCITT Group 4 or JBIG2 (or 1-bit Flate, once resampled or packed from more bits) when that is smaller, up to 16 JBIG2 images sharing one symbol dictionary (/JBIG2Globals) where that is smaller still (image masks and DeviceGray images named directly, of at most 64 Mi pixels, which redaction can store again without it), Group 3 fax images, JBIG2 images, black-and-white RGB and indexed images using only palette entries 0 and 1 among them, counted in images_recompressed; a picture's stencil /Mask and one-bit /SMask are stored again the same way, at their size, not resampled and sharing no dictionary, counted as images; retain resamples only, a CCITT image staying CCITT, a JBIG2 image JBIG2 and any other becoming Flate). Images past what one run may decode stay as they are, counted in images_refused; streams it only stores with Flate past that stay LZW, uncounted. Images are measured where pages draw them and replaced only when smaller. discard_*: thumbnails (default true), alternate_images (true), tags, search_index (removes the catalog's /PieceInfo entries whose application name contains \"index\" in any letter case; search_indexes), print_settings (entries removed: print_settings), form_actions (submit, import and reset actions removed: form_actions; the fields and links stay, and the actions chained after one still run); flate_unencoded (true); object_streams (default true; always off for 1.4); lzw_to_flate (true) decodes LZW streams and stores them with Flate instead, leaving any it cannot decode unchanged (lzw_streams counts the streams converted); flate_predictor: off (default), png or auto PNG-predicts the image samples stored with Flate (colour and grey images set to zip, which are then stored again at their size if they are 8-bit and eligible for recompression (a JPEG one set to zip is converted to Flate with or without this option), the soft mask of any colour or grey image it resamples, JPEG ones included, 1-bit Flate images, and unfiltered images flate_unencoded compresses), auto only where that is smaller (images_predicted); remove_invalid_links and remove_unreferenced_dests (true); discard_external_refs takes GoToR, GoToE, Launch and ImportData actions, and Thread actions with /F, out of links and bookmarks, removes a link left with nothing to do, and keeps links within the document and web links (external_links, external_bookmarks); images and forms the pages list but never draw are always dropped (unused_xobjects). discard: Remove Hidden Information categories (metadata, attachments, comments, form-fields, hidden-text, hidden-layers, bookmarks, links-actions-scripts, private-data; private-data also takes PdfCraft's form field signer labels, recipients' email addresses, out of the copy). Signed documents are refused, and so is a copy that does not reopen with its pages (nothing is written), as doc_save refuses one, and so are documents whose security doesn't allow changes. target_bytes (optional): if the copy is larger, retry with up to 5 progressively stronger image settings (downsample to at most 110, 96, 72, 54, 36 ppi, applied to colour and grey images; images set to JPEG also get JPEG quality at most 45, 35, 28, 20, 12, while zip and retain images keep their encoding and only get the lower ppi) and stop at the first copy that fits; reports target_reached, attempts and target_settings, and writes the smallest copy with target_reached false when none fits. A stronger attempt whose smaller copy does not reopen ends the retries, and the smallest copy that reopened is written. Without it nothing changes. The open document is unchanged.")
            .cmd("optimize.advanced")
            .with(schema(
                json!({
                    "doc": doc(),
                    "path": { "type": "string" },
                    "preset": { "type": "string", "enum": ["standard", "mobile"] },
                    "compatibility": { "type": "string", "enum": ["retain", "1.4", "1.5", "1.6", "1.7", "2.0"] },
                    "merge_fragments": { "type": "boolean" },
                    "color": { "type": "object" },
                    "gray": { "type": "object" },
                    "mono": { "type": "object" },
                    "target_bytes": { "type": "integer", "minimum": 1 },
                    "discard_thumbnails": { "type": "boolean" },
                    "discard_alternate_images": { "type": "boolean" },
                    "discard_tags": { "type": "boolean" },
                    "discard_search_index": { "type": "boolean" },
                    "discard_print_settings": { "type": "boolean" },
                    "discard_form_actions": { "type": "boolean" },
                    "flate_unencoded": { "type": "boolean" },
                    "object_streams": { "type": "boolean" },
                    "lzw_to_flate": { "type": "boolean" },
                    "flate_predictor": { "type": "string", "enum": ["off", "png", "auto"] },
                    "remove_invalid_links": { "type": "boolean" },
                    "remove_unreferenced_dests": { "type": "boolean" },
                    "discard_external_refs": { "type": "boolean" },
                    "discard": { "type": "array", "items": { "type": "string" } },
                }),
                &["doc", "path"],
            )),
        t("doc_flatten", "Flatten", "Merge comment and/or form field appearances into the page content, so they print and display everywhere but can no longer be edited. Flattening the fields of an XFA form also takes the XFA out (its template, data and scripts), so Adobe's viewers show the baked pages rather than laying the form out again. Undoable until saved.")
            .destructive()
            .with(schema(json!({ "doc": doc(), "comments": { "type": "boolean", "description": "Default true." }, "fields": { "type": "boolean", "description": "Default true." } }), &["doc"])),
        t(
            "xfa_to_static",
            "Convert an XFA form to a static form",
            "Make an XFA form an ordinary PDF form: the XFA packets (template, data, scripts) and PdfCraft's private keys go; the pages as laid out and the fields with their values stay, so every viewer shows the same form and none lays it out again. Its scripts no longer run. Undoable until saved.",
        )
        .destructive()
        .cmd("form.static")
        .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("sign_preview", "Check before signing", "Sign ▸ Check before signing: what in the document could make it look or behave differently later (JavaScript, XFA, field and link actions, media, comments, layers, attachments, fonts that aren't embedded). Each finding has id, message, count and names. An empty list is not a guarantee.")
            .ro()
            .cmd("sign.preview")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("doc_history", "Undo history", "Edit ▸ Undo history: the steps edit_undo would take back (undo) and edit_redo would put back (redo), each list with the next step first. Also the names of the document's checkpoints, oldest first.")
            .ro()
            .cmd("edit.history")
            .with(schema(json!({ "doc": doc() }), &["doc"])),
        t("checkpoint_add", "Add checkpoint", "Edit ▸ Add checkpoint: keep the document as it is now under a name (one line, at most 100 characters, not already used), to restore later with checkpoint_restore. At most 20 checkpoints. Nothing in the document or its file changes; checkpoints last until the document is closed, and are discarded by Revert, by signing, and by applying, undoing or redoing a change that takes content out or changes the security (redactions, sanitizing, removing hidden information, protection).")
            .cmd("edit.checkpoint")
            .with(schema(json!({ "doc": doc(), "name": {"type":"string"} }), &["doc", "name"])),
        t("checkpoint_restore", "Restore checkpoint", "Bring back the checkpoint as one edit, which edit_undo takes back. The checkpoint is kept. Checkpoint names are listed by doc_history.")
            .cmd("edit.checkpoint_restore")
            .with(schema(json!({ "doc": doc(), "name": {"type":"string"} }), &["doc", "name"])),
        t("checkpoint_delete", "Delete checkpoint", "Forget the checkpoint. Nothing in the document changes.")
            .cmd("edit.checkpoint_delete")
            .with(schema(json!({ "doc": doc(), "name": {"type":"string"} }), &["doc", "name"])),
        t("edit_undo", "Undo", "Undo the last edit of a document.").cmd("edit.undo").with(schema(json!({ "doc": doc() }), &["doc"])),
        t("edit_redo", "Redo", "Redo the last undone edit of a document.").cmd("edit.redo").with(schema(json!({ "doc": doc() }), &["doc"])),
        t("command_list", "List commands", "Every registered PdfCraft command with its menu, shortcut, whether it is enabled now, and the tool that automates it.")
            .ro()
            .with(schema(json!({ "doc": doc(), "filter":{"type":"string"}, "enabled_only":{"type":"boolean"} }), &[])),
        t("command_run", "Run a command", "Run a registry command through its headless tool. Pass that tool's arguments in params (see command_list). Unknown params are ignored with warnings; path confinement still applies.")
            .destructive().with(schema(json!({"id":{"type":"string"},"params":{"type":"object"}}), &["id"])),
        t("command_batch", "Run several commands", "Run steps in order (at most 1000). Returns completed/failed counts and per-step ok/result/error; stop_on_error defaults to true.")
            .destructive().with(schema(json!({"steps":{"type":"array","items":schema(json!({"id":{"type":"string"},"params":{"type":"object"}}), &["id"])},"stop_on_error":{"type":"boolean"}}), &["steps"])),
        t("doc_inspect", "Inspect open documents", "With doc, return doc_info; otherwise return information for every open document (empty documents array when none are open).")
            .ro().with(schema(json!({"doc":doc()}), &[])),
        t("render_preview", "Render a preview", "Render a PNG bounded by max_side (default 1024), without changing or saving the document. Page defaults to 1; doc may be omitted when exactly one document is open. Render warnings follow the image as page_render gives them.")
            .ro().with(schema(json!({"doc":doc(),"page":{"type":"integer","minimum":1},"max_side":{"type":"integer","minimum":1,"maximum":4096}}), &[])),
    ]
}

static TOOLS: std::sync::LazyLock<Vec<ToolDef>> = std::sync::LazyLock::new(tools);

pub(crate) fn find(name: &str) -> Option<&'static ToolDef> {
    TOOLS.iter().find(|t| t.name == name)
}

/// Commands a tool runs besides its own [`ToolDef::command`], each with the argument that makes
/// the tool do what the command does: Update header & footer is `doc_header_footer`'s `update`.
const MORE_COMMANDS: &[(&str, &str, &str)] =
    &[("edit.header_footer.update", "doc_header_footer", "update"), ("page.duplicate_before", "page_duplicate", "at")];

pub(crate) fn tool_for_command(id: &str) -> Option<&'static str> {
    let more = || MORE_COMMANDS.iter().find(|(command, ..)| *command == id).map(|(_, tool, _)| *tool);
    TOOLS.iter().find(|t| t.command == Some(id)).map(|t| t.name).or_else(more)
}

/// The argument command `id` needs, when its tool does something else without it.
pub(crate) fn command_needs(id: &str) -> Option<&'static str> {
    MORE_COMMANDS.iter().find(|(command, ..)| *command == id).map(|(.., arg)| *arg)
}

/// Reject unknown and missing arguments (types are checked when each value is read).
pub(crate) fn check_args(def: &ToolDef, args: &Value) -> Result<(), ToolError> {
    let obj = args.as_object().ok_or_else(|| ToolError::InvalidArgs("arguments must be a JSON object".into()))?;
    let props = def.input_schema["properties"].as_object().cloned().unwrap_or_default();
    if let Some(k) = obj.keys().find(|k| !props.contains_key(*k)) {
        let known: Vec<&str> = props.keys().map(String::as_str).collect();
        return Err(ToolError::InvalidArgs(format!("{}: unknown argument {k:?} (expected: {})", def.name, known.join(", "))));
    }
    for r in def.input_schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if obj.get(r).is_none_or(Value::is_null) {
            return Err(ToolError::InvalidArgs(format!("{}: missing argument {r}", def.name)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Each extra command is a registered one, run by a tool that takes the argument it needs.
    #[test]
    fn more_commands_name_real_commands_tools_and_arguments() {
        for (command, tool, arg) in super::MORE_COMMANDS {
            assert!(pdfcraft_engine::commands::command(command).is_some(), "{command} is not registered");
            assert!(super::TOOLS.iter().all(|t| t.command != Some(*command)), "{command} already has a tool");
            let def = super::find(tool).unwrap_or_else(|| panic!("{tool} is not a tool"));
            assert!(def.input_schema["properties"].get(*arg).is_some(), "{tool} takes no {arg}");
            assert_eq!(super::tool_for_command(command), Some(*tool));
        }
    }
}
