//! The crate's integration tests, linked into one test binary. `perf.rs` keeps its own process:
//! its frame-time budgets would charge each measurement for the other tests running beside it.

mod support;

/// Tests that render pixels (`h.render()`) take this first, so only one wgpu device exists at a
/// time. Lavapipe crashes when another test creates its Vulkan instance meanwhile (segfault in
/// `vkCreateSampler` during a concurrent `vkCreateInstance`). On machines without a GPU, wgpu falls
/// back to Microsoft's WARP, whose ARM64 pixel-shader JIT crashes (access violation in
/// `d3d10warp!PixelJitProgram::ClassifyVars`) when two devices compile at once, as on GitHub's
/// Windows 11 ARM64 runner. Hold it for the whole test (declared before the harness, so it's
/// released after the device is dropped).
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gpu() -> std::sync::MutexGuard<'static, ()> {
    // A test that panicked while holding it leaves nothing to clean up.
    GPU.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A process runs at most 16 document script workers, and every test here shares that process, so the JavaScript
/// tests take turns: past the limit a script never starts and its test times out. Declared before the harness, so
/// it's released after the document's worker is gone.
static SCRIPTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn scripts() -> std::sync::MutexGuard<'static, ()> {
    SCRIPTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

mod accessibility;
mod actions;
mod agents;
mod ai;
mod align_distribute;
mod animate;
mod articles_panel;
mod associated_files;
mod attach_picker_target;
mod attachment_row;
mod bates_files;
mod bookmark_position;
mod bookmark_web_address;
mod bookmarks;
mod bookmarks_io;
mod bulk_fields;
mod buttons;
mod camera;
mod clipboard_isolation;
mod column_select;
mod combine_grid;
mod commands;
mod comment_pin;
mod comment_types;
mod comments;
mod compare;
mod content;
mod control;
mod create;
mod date_format;
mod destinations_panel;
mod dialog_chrome;
mod document_actions;
mod document_links;
mod edit;
mod editing;
mod editor_taps;
mod embedded_links;
mod export;
mod fast_web_view;
mod field_signer;
mod field_triggers;
mod fill_sign;
mod find_bookmarks;
mod find_comments;
mod find_replace;
mod folder_search;
mod folders;
mod fonts;
mod form_reminder;
mod forms;
mod grid;
mod history;
mod identity;
mod image_opacity;
mod ink_manager;
mod insert_clipboard;
mod javascript;
mod javascripts_window;
mod keyboard_only;
mod layer_actions;
mod layout_table;
mod legacy_settings;
mod link_object_actions;
mod links;
mod long_pastes;
mod macos_localizations;
mod make_accessible;
mod marks;
mod media_actions_ui;
mod min_window;
mod model3d_view;
mod named_links;
mod new_window;
mod object_properties;
mod object_selection;
mod ocr;
mod office_batch;
mod open_action;
mod optimize;
mod optimize_batch;
mod organize_drag;
mod page_scale;
mod page_scale_shared;
mod page_selection_menu;
mod page_tool_choices;
mod page_view;
mod pageboxes;
mod pages_panel_drop;
mod pan_zoom;
mod panel_snapshots;
mod paragraph_spacing;
mod paste_ownership;
mod pdf20_structure;
mod pdf_links;
mod pdfx_verify;
mod pickers;
mod pinned_tools;
mod pointer;
mod portfolio;
mod preferences;
mod prefs_login_name;
mod prepare;
mod print;
mod print_custom_paper_names;
mod print_late_printer_list;
mod print_presets_ui;
mod print_readiness;
mod properties_session;
mod protect;
mod reading_colors;
mod recent_files;
mod recovery;
mod redact;
mod redact_folder;
mod redact_pattern;
mod reference_xobjects_ui;
mod reload;
mod role_class_map;
mod rulers;
mod scan_clean;
mod script_noop;
mod scrollbars;
mod search_open_docs;
mod search_position;
mod show_boxes;
mod side_panels;
mod sign_preview;
mod signature_lock_seed;
mod signature_report;
mod signing;
mod signing_handoff;
mod signing_plan_check;
mod signing_plan_window;
mod snapshot_tabs;
mod split_template;
mod split_view;
mod split_view_edits;
mod split_view_find;
mod split_view_render;
mod stamps;
mod status_layers;
mod suggest_bookmarks;
mod text_select;
mod theme;
mod trust_signer;
mod ui;
mod updates;
mod view;
mod viewer;
mod viewer_prefs;
mod white_margins;
mod xfa;
