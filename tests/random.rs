//! Random strings, from a fixed seed: parsing never panics, what parses reads back as it came,
//! builds again from its parts, saves and restores, and a shown string with something hidden does
//! not parse.

mod support;

use guamo::{ConnectionString, Dialect, PathUri, Standard};
use support::{Desktop, Hostless, Postgres, Random, Sqlite, rebuilt, same_parts};

const SEED: u64 = 0x6775_616d_6f21;
const ROUNDS: usize = 20_000;

fn check_connection(text: &str, dialect: &dyn Dialect) {
    let Ok(parsed) = ConnectionString::parse(text, dialect) else {
        return;
    };
    assert_eq!(parsed.as_str_with_secrets(), text);
    let shown = parsed.to_string();
    if shown != text {
        assert!(
            ConnectionString::parse(&shown, dialect).is_err(),
            "{text:?} shown as {shown:?}"
        );
    }
    let _ = format!("{parsed:?}");
    let _ = parsed.options().map(|pair| format!("{pair:?}")).count();
    same_parts(&parsed, &rebuilt(&parsed, dialect));
    let saved = parsed.saved(|key| key.len() % 2 == 0);
    let restored = ConnectionString::restore(saved.text(), saved.taken(), dialect)
        .unwrap_or_else(|why| panic!("{text:?} saved as {saved:?}: {why}"));
    assert_eq!(restored.password(), parsed.password(), "{text:?}");
    let mut before: Vec<_> = parsed
        .options()
        .map(|p| (p.key().to_string(), p.value().map(str::to_string)))
        .collect();
    let mut after: Vec<_> = restored
        .options()
        .map(|p| (p.key().to_string(), p.value().map(str::to_string)))
        .collect();
    before.sort();
    after.sort();
    assert_eq!(before, after, "{text:?}");
}

fn check_path(text: &str) {
    let Ok(parsed) = PathUri::parse(text) else {
        return;
    };
    assert_eq!(parsed.as_str(), text);
    assert_eq!(parsed.to_string().parse::<PathUri>().as_ref(), Ok(&parsed));
    let clean = !parsed.components().any(|part| {
        let decoded = part.decode();
        decoded
            .split(|b| *b == b'/' || *b == b'\\')
            .any(|piece| piece == b"..")
            || decoded.iter().any(|b| *b < 0x20 || *b == 0x7F)
            || part
                .decode_utf8()
                .is_some_and(|name| name.chars().any(char::is_control))
    });
    assert_eq!(parsed.is_under(&parsed), clean, "{text:?}");
    if let Ok(child) = parsed.child("x y") {
        assert_eq!(child.is_under(&parsed), clean, "{text:?} -> {child}");
        assert_eq!(
            child.parent().map(|p| p.components().count()),
            Some(parsed.components().count()),
            "{text:?}"
        );
    }
    let _ = parsed.parent();
    let _ = parsed.inner();
    let _ = parsed.without_query();
    let _ = parsed.to_unix_path();
    let _ = parsed.to_windows_path();
    if let Ok(path) = parsed.to_unix_path() {
        let again = PathUri::from_unix_path(&path).expect("a path from an address is absolute");
        assert_eq!(again.to_unix_path().unwrap(), path, "{text:?}");
    }
    if let Ok(path) = parsed.to_windows_path() {
        let again = PathUri::from_windows_path(&path)
            .unwrap_or_else(|why| panic!("{text:?} -> {path:?}: {why}"));
        assert_eq!(again.to_windows_path().unwrap(), path, "{text:?}");
    }
}

#[test]
fn random_strings_parse_or_are_refused_and_what_parses_reads_back_as_it_came() {
    let mut random = Random::new(SEED);
    let dialects: [&dyn Dialect; 5] = [&Standard, &Desktop, &Postgres, &Sqlite, &Hostless];
    let mut parsed = 0;
    for _ in 0..ROUNDS {
        let text = random.address(12);
        for dialect in dialects {
            check_connection(&text, dialect);
        }
        parsed += usize::from(ConnectionString::parse(&text, &Desktop).is_ok());
        check_path(&text);
    }
    assert!(
        parsed > ROUNDS / 20,
        "the strings reach the parser: {parsed} parsed"
    );
}

#[test]
fn random_local_paths_go_there_and_back() {
    let mut random = Random::new(SEED ^ 1);
    for _ in 0..ROUNDS {
        let mut bytes = vec![b'/'];
        for _ in 0..random.below(10) {
            bytes.extend_from_slice(
                [
                    b"a".as_slice(),
                    b"/",
                    b"%",
                    b"#",
                    b"?",
                    b"\\",
                    b" ",
                    b"\xff",
                    b"\xc3\xa9",
                    b"..",
                    b"//",
                ][random.below(11)],
            );
        }
        let address = PathUri::from_unix_path(&bytes).unwrap();
        assert_eq!(address.to_unix_path().unwrap(), bytes, "{address}");
        let mut windows =
            String::from(["C:\\", "\\\\server\\share\\", "\\\\?\\D:\\"][random.below(3)]);
        for _ in 0..random.below(8) {
            windows.push_str(["a", "\\", "/", "%", "#", "?", " ", "é", "x.y"][random.below(9)]);
        }
        let address = PathUri::from_windows_path(&windows).unwrap();
        let back = address.to_windows_path().unwrap();
        assert_eq!(
            PathUri::from_windows_path(&back).unwrap(),
            address,
            "{windows:?} -> {back:?}"
        );
    }
}
