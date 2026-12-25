// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Addresses that are easy to misread: a folder named with a `!`, a device named as a host, an IP literal with no brackets, a
//! dialect whose hidden values overlap.

use guamo::dialect::RestValue;
use guamo::{ConnectionString, Dialect, Error, LocalError, PathUri, Problem, Standard};

fn uri(text: &str) -> PathUri {
    PathUri::parse(text).unwrap_or_else(|why| panic!("{text}: {why}"))
}

#[test]
fn a_folder_whose_name_ends_in_a_bang_is_a_folder() {
    for path in ["/home/ana/Yahoo!/a", "/a!/b!/c", "/x!"] {
        let address = PathUri::from_unix_path(path.as_bytes()).unwrap();
        assert_eq!(
            address.to_unix_path().unwrap(),
            path.as_bytes(),
            "{address}"
        );
    }
    let windows = PathUri::from_windows_path(r"C:\Yahoo!\a").unwrap();
    assert_eq!(windows.to_windows_path().unwrap(), r"C:\Yahoo!\a");
    // Written by hand, the `!` as it is.
    assert_eq!(
        uri("file:///home/Yahoo!/a").to_unix_path().unwrap(),
        b"/home/Yahoo!/a"
    );
    assert!(uri("file:///home/Yahoo!/a").inner().is_none());
    for base in ["https://h/x!", "file:///x!"] {
        let base = uri(base);
        let child = base.child("b").unwrap();
        assert!(child.is_under(&base), "{child}");
        assert_eq!(child.parent().unwrap(), base);
    }
    assert!(uri("https://h/Yahoo!/a").is_under(&uri("https://h/")));
}

#[test]
fn an_archive_in_such_a_folder_keeps_its_members() {
    let archive = PathUri::from_unix_path(b"/Yahoo!/a.zip").unwrap();
    let root = PathUri::archive("zip", &archive).unwrap();
    let member = root.join("b/c").unwrap();
    assert_eq!(member.inner().unwrap(), archive);
    assert_eq!(member.components().count(), 2);
    assert!(member.is_under(&root));
}

#[test]
fn a_device_is_not_a_host() {
    for text in [
        "file://./C:/secret",
        "file://./pipe/x",
        "file://%3F/C:/x",
        "file://%2E/PhysicalDrive0",
    ] {
        assert_eq!(
            uri(text).to_windows_path(),
            Err(Error::Local(LocalError::OtherHost)),
            "{text}"
        );
    }
    for path in [r"\\.\pipe\x", r"\\?\GLOBALROOT\Device\x", r"\\?\\\.\x"] {
        assert!(PathUri::from_windows_path(path).is_err(), "{path}");
    }
}

#[test]
fn an_address_with_no_path_names_no_file() {
    for text in ["file:", "file://", "file://localhost"] {
        assert_eq!(
            uri(text).to_unix_path(),
            Err(Error::Local(LocalError::NotAbsolute)),
            "{text}"
        );
    }
    assert_eq!(uri("file:///").to_unix_path().unwrap(), b"/");
    // `C:` is the current folder of drive C.
    assert_eq!(
        PathUri::from_windows_path("C:"),
        Err(Error::Local(LocalError::NotAbsolute))
    );
}

#[test]
fn an_ip_literal_needs_its_brackets() {
    for text in ["vnc://::1", "vnc://fe80::1:5900/x", "vnc://user@::1"] {
        assert!(
            matches!(
                ConnectionString::parse(text, &Standard),
                Err(Error::At {
                    problem: Problem::Bracket,
                    ..
                })
            ),
            "{text}"
        );
    }
    assert!(PathUri::parse("file://::1/x").is_err());
    let read = ConnectionString::parse("vnc://[::1]:5900", &Standard).unwrap();
    assert_eq!(read.host().unwrap().name(), "::1");
}

#[test]
fn a_dialect_whose_hidden_values_overlap_shows_none_of_them() {
    struct Overlapping;
    impl Dialect for Overlapping {
        fn owns_rest(&self, _: &str) -> bool {
            true
        }
        fn hidden_in_rest(&self, _: &str) -> Vec<RestValue> {
            vec![
                RestValue::new("b", 4..8),
                RestValue::new("a", 2..6),
                RestValue::new("c", 3..5),
            ]
        }
    }
    let read = ConnectionString::parse("db:0123456789", &Overlapping).unwrap();
    assert_eq!(read.to_string(), "db:01***89");
    let saved = read.saved(|_| false);
    assert_eq!(saved.text(), "db:0189");
}
