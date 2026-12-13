//! A test run must leave the person's clipboard alone: tests build the app over an in-memory one.

use std::path::Path;

/// Only the app itself opens the system clipboard. Every other mention of it, above all in a test,
/// is one that could overwrite what the person running the tests had copied.
#[test]
fn only_the_app_itself_opens_the_system_clipboard() {
    // Spelled in two halves so this file does not count itself.
    let name = concat!("System", "Clipboard");
    // The app's own services, a comment on them, and the Wayland backend over it.
    let allowed = [("ui-egui/src/app.rs", 1), ("ui-egui/src/app/clipboard.rs", 1), ("ui-egui/src/app/clipboard/wayland.rs", 3)];
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut folders = vec![repo.join("crates"), repo.join("apps")];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("reads the source folder") {
            let path = entry.expect("reads an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let count = std::fs::read_to_string(&path).expect("reads a source file").matches(name).count();
                let file = path.to_string_lossy().replace('\\', "/");
                if count > 0 && !allowed.iter().any(|(known, uses)| file.ends_with(known) && count == *uses) {
                    found.push((file, count));
                }
            }
        }
    }
    assert!(found.is_empty(), "use MemoryClipboard in tests; {name} found in {found:?}");
}
