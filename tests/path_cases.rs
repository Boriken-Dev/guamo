//! Cases a reader of files by address needs: the scheme rule, a query parameter, a child, the
//! address without its query, staying below a source however a `..` is written, and `file:`
//! addresses read back as local paths.

use guamo::{LocalError, PathUri};

fn uri(text: &str) -> PathUri {
    text.parse().unwrap_or_else(|why| panic!("{text}: {why}"))
}

#[test]
fn a_scheme_is_two_or_more_characters_and_a_drive_letter_is_none() {
    assert_eq!(uri("https://x").scheme(), "https");
    assert!(uri("HTTPS://x").scheme().eq_ignore_ascii_case("https"));
    assert_eq!(uri("git+https://x/y").scheme(), "git+https");
    for none in [
        "C:/x",
        "C:\\x",
        "/home/x",
        "D:/models/whisper.json",
        "1ab:x",
    ] {
        assert!(none.parse::<PathUri>().is_err(), "{none}");
    }
    assert!(format!("{}:x", "a".repeat(33)).parse::<PathUri>().is_err());
}

#[test]
fn a_query_parameter_is_read_and_the_query_is_cut() {
    let address = uri("git+https://h/o/r.git!/a.toml?ref=dev&x=1#frag");
    assert_eq!(address.query_value("ref"), Some("dev"));
    assert_eq!(address.query_value("x"), Some("1"));
    assert_eq!(address.query_value("y"), None);
    assert_eq!(
        address.without_query().as_str(),
        "git+https://h/o/r.git!/a.toml"
    );
    assert_eq!(address.fragment(), Some("frag"));
}

#[test]
fn a_child_appends_one_segment_and_keeps_the_query() {
    assert_eq!(
        uri("hf://o/n?ref=main")
            .child("ggml base.bin")
            .unwrap()
            .as_str(),
        "hf://o/n/ggml%20base.bin?ref=main"
    );
    assert_eq!(
        uri("https://h/dist/").child("index.json").unwrap().as_str(),
        "https://h/dist/index.json"
    );
    for bad in ["", ".", "..", "a/b", "a\\b", "a\u{0}b"] {
        assert!(uri("https://h/").child(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_plain_path_takes_a_child_as_a_local_path_does() {
    let windows = PathUri::from_windows_path("D:/a b")
        .unwrap()
        .child("c d.txt")
        .unwrap();
    assert_eq!(windows.to_windows_path().unwrap(), r"D:\a b\c d.txt");
    let unix = PathUri::from_unix_path(b"/srv/a?b")
        .unwrap()
        .child("c#d")
        .unwrap();
    assert_eq!(unix.to_unix_path().unwrap(), b"/srv/a?b/c#d");
}

#[test]
fn a_generator_stays_below_its_source_however_a_dot_dot_is_written() {
    let base = uri("file:///tmp/below/source");
    assert!(uri("file:///tmp/below/source/a.txt").is_under(&base));
    for way in [
        "../other.txt",
        "%2e%2e/other.txt",
        ".%2E/other.txt",
        "..%2Fother.txt",
        "%2e%2e%5cother.txt",
        "sub%2f..%2f../other.txt",
        ".\t./other.txt",
    ] {
        assert!(
            !uri(&format!("file:///tmp/below/source/{way}")).is_under(&base),
            "{way:?}"
        );
    }
    // In a plain path a `?` or a `#` is a character of a name, and what follows it is still the path.
    let plain = PathUri::from_unix_path(b"/tmp/below/source").unwrap();
    assert!(
        PathUri::from_unix_path(b"/tmp/below/source/a.txt")
            .unwrap()
            .is_under(&plain)
    );
    for way in ["x?/../../other.txt", "x#/../../other.txt"] {
        let below = PathUri::from_unix_path(format!("/tmp/below/source/{way}").as_bytes()).unwrap();
        assert!(!below.is_under(&plain), "{way}");
        let windows = PathUri::from_windows_path(&format!(r"C:\below\source\{way}")).unwrap();
        assert!(
            !windows.is_under(&PathUri::from_windows_path(r"C:\below\source").unwrap()),
            "{way}"
        );
    }
    // An encoded slash that climbs nowhere is part of a name: a repository's place in an API's address.
    assert!(uri("demo://root/group%2Fname").is_under(&uri("demo://root")));
}

#[test]
fn a_folder_on_this_computer_is_a_file_address() {
    let address = PathUri::from_unix_path(b"/srv/overlays").unwrap();
    assert_eq!(address.as_str(), "file:///srv/overlays");
    assert_eq!(address.to_unix_path().unwrap(), b"/srv/overlays");
    assert_eq!(
        uri("file:///C:/repos/a%20b").to_windows_path().unwrap(),
        r"C:\repos\a b"
    );
    assert_eq!(
        uri("https://example.org/x").to_unix_path(),
        Err(LocalError::NotFile.into())
    );
    assert_eq!(
        uri("file://localhost/srv/overlays").to_unix_path().unwrap(),
        b"/srv/overlays"
    );
    assert_eq!(
        uri("file:///srv/a%20b").to_unix_path().unwrap(),
        b"/srv/a b"
    );
    assert_eq!(
        uri("hf://owner/name").to_unix_path(),
        Err(LocalError::NotFile.into())
    );
    let lists = PathUri::from_windows_path(r"C:\tmp\my lists\servers.json").unwrap();
    assert!(lists.as_str().contains("my%20lists"), "{lists}");
}

#[test]
fn the_folder_a_local_repository_names_is_read_from_its_address_or_its_path() {
    assert_eq!(
        uri("file:///srv/my%20lists").to_unix_path().unwrap(),
        b"/srv/my lists"
    );
    assert_eq!(
        uri("file:///C:/my%20lists").to_windows_path().unwrap(),
        r"C:\my lists"
    );
    // A plain path is no address: nothing decodes it.
    let plain = PathUri::from_unix_path(b"/srv/my%20lists").unwrap();
    assert_eq!(plain.to_unix_path().unwrap(), b"/srv/my%20lists");
    let plain = PathUri::from_windows_path("C:/my lists").unwrap();
    assert_eq!(plain.to_windows_path().unwrap(), r"C:\my lists");
}
