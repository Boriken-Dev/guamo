//! House rules a test holds: no file of the library holds `unsafe`, and none keeps state for the
//! process.

use std::path::Path;

fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).expect("the source folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).expect("a source file");
            found.push((path.display().to_string(), text));
        }
    }
}

fn library() -> Vec<(String, String)> {
    let mut found = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.len() > 5, "the sources are found");
    found
}

#[test]
fn no_file_of_the_library_holds_unsafe() {
    for (path, text) in library() {
        let lines = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"));
        for line in lines {
            let unsafe_code = line.contains("unsafe ") || line.contains("unsafe{");
            assert!(
                !unsafe_code || line.contains("forbid(unsafe_code)"),
                "{path}: {line}"
            );
        }
    }
}

#[test]
fn the_library_keeps_no_state_for_the_process() {
    for (path, text) in library() {
        for word in [
            "static ",
            "OnceLock",
            "LazyLock",
            "thread_local!",
            "OnceCell",
        ] {
            let used = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .any(|line| line.contains(word) && !line.contains("'static"));
            assert!(!used, "{path} uses {word}");
        }
    }
}
