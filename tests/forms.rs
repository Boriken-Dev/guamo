//! The table of forms: one test a row. Each row parses by the dialect its scheme has, reads back
//! as written, builds again from its parts to the same parts, and shows no secret.

mod support;

use guamo::{ConnectionString, PathUri};
use support::{dialect_of, parse, rebuilt, same_parts};

/// Parses `text`, checks the round trips, and hands the result to the row's own checks.
fn row(text: &str) -> ConnectionString {
    let parsed = parse(text).unwrap_or_else(|why| panic!("{text}: {why}"));
    assert_eq!(parsed.as_str_with_secrets(), text, "read back as written");
    assert_eq!(parse(parsed.as_str_with_secrets()).unwrap(), parsed);
    let again = rebuilt(&parsed, dialect_of(text));
    same_parts(&parsed, &again);
    if parsed.saved(|_| false).taken().is_empty() {
        assert_eq!(parsed.to_string(), text, "nothing to hide");
    } else {
        assert_ne!(parsed.to_string(), text, "something hidden");
    }
    parsed
}

fn path_row(text: &str) -> PathUri {
    let parsed: PathUri = text.parse().unwrap_or_else(|why| panic!("{text}: {why}"));
    assert_eq!(parsed.as_str(), text);
    assert_eq!(parsed.to_string().parse::<PathUri>().unwrap(), parsed);
    parsed
}

// PostgreSQL

#[test]
fn postgres_a_user_at_a_host_and_a_database() {
    let parsed = row("postgres://user@db1/app");
    assert_eq!(parsed.user().as_deref(), Some("user"));
    assert_eq!(parsed.host().unwrap().name(), "db1");
    assert_eq!(parsed.path(), "/app");
}

#[test]
fn postgresql_is_the_same_kind() {
    let parsed = row("postgresql://user@db1/app");
    assert_eq!(parsed.host().unwrap().name(), "db1");
}

#[test]
fn postgres_several_hosts_each_with_its_port() {
    let parsed = row("postgres://user@db1:5432,db2:5433,[::1]/app");
    let hosts: Vec<(String, Option<u16>)> = parsed
        .hosts()
        .map(|host| (host.name().into_owned(), host.port()))
        .collect();
    assert_eq!(
        hosts,
        [
            ("db1".into(), Some(5432)),
            ("db2".into(), Some(5433)),
            ("::1".into(), None)
        ]
    );
}

#[test]
fn postgres_no_host_with_the_socket_folder_in_an_option() {
    let parsed = row("postgres:///app?host=/run/pg");
    assert_eq!(parsed.hosts().count(), 0);
    assert_eq!(parsed.path(), "/app");
    assert_eq!(parsed.option("host").as_deref(), Some("/run/pg"));
}

#[test]
fn postgres_libpq_key_value_text_after_the_scheme() {
    let parsed = row("postgres:host=db1 dbname=app");
    assert!(parsed.is_opaque());
    assert_eq!(parsed.rest(), "host=db1 dbname=app");
    let secret = row("postgres:host=db1 password=s3cret dbname=app");
    assert_eq!(
        secret.to_string(),
        "postgres:host=db1 password=*** dbname=app"
    );
}

// SQLite: all of the rest is the path.

#[test]
fn sqlite_every_spelling_of_a_path_is_kept_as_written() {
    for (text, rest) in [
        ("sqlite:/data/app.db", "/data/app.db"),
        ("sqlite:data/app.db", "data/app.db"),
        ("sqlite:C:/data/app.db", "C:/data/app.db"),
        ("sqlite://data/app.db", "//data/app.db"),
        ("sqlite:///data/app.db", "///data/app.db"),
        ("sqlite::memory:", ":memory:"),
        ("sqlite:file:/x?vfs=memdb", "file:/x?vfs=memdb"),
    ] {
        let parsed = row(text);
        assert!(parsed.is_opaque(), "{text}");
        assert_eq!(parsed.rest(), rest, "{text}");
    }
}

#[test]
fn files_a_folder_of_records() {
    assert_eq!(row("files:/data/x").rest(), "/data/x");
}

// Remote desktops

#[test]
fn vnc_a_host_and_a_port() {
    let parsed = row("vnc://host:5900");
    assert_eq!(parsed.host().unwrap().port(), Some(5900));
}

#[test]
fn vnc_over_a_websocket_and_a_bare_websocket() {
    assert_eq!(row("vnc+ws://host:6080/websockify").path(), "/websockify");
    assert_eq!(row("ws://host:6080/path").path(), "/path");
}

#[test]
fn rdp_its_own_key_type_value_form() {
    let parsed = row("rdp://full%20address=s:host:3389&audiomode=i:2");
    assert!(parsed.is_opaque());
    assert_eq!(parsed.rest(), "//full%20address=s:host:3389&audiomode=i:2");
}

#[test]
fn rfc_7869_names_read_by_a_dialect_that_lowers_keys() {
    let parsed = row("vnc://host:5907?IdHash=abc123&IdHashAlgorithm=sha256&VncPassword=s3cret");
    assert_eq!(parsed.option("idhash").as_deref(), Some("abc123"));
    assert_eq!(parsed.option("IdHashAlgorithm").as_deref(), Some("sha256"));
    assert!(!parsed.to_string().contains("s3cret"));
}

// No host

#[test]
fn shell_no_host_and_no_path() {
    let parsed = row("shell://");
    assert!(parsed.has_authority());
    assert_eq!(parsed.hosts().count(), 0);
}

#[test]
fn a_pipe_by_name_with_no_authority() {
    let parsed = row("agent+pipe:session-1");
    assert!(!parsed.has_authority());
    assert_eq!(parsed.path(), "session-1");
}

// LDAP

#[test]
fn ldap_and_ldaps() {
    assert_eq!(
        row("ldap://ldap.example/dc=example,dc=org").path(),
        "/dc=example,dc=org"
    );
    assert_eq!(
        row("ldaps://ldap.example:636").host().unwrap().port(),
        Some(636)
    );
    assert_eq!(row("ldap:///dc=example").hosts().count(), 0);
}

#[test]
fn ldapi_the_socket_path_coded_as_the_host() {
    let parsed = row("ldapi://%2frun%2fldapi");
    let host = parsed.host().unwrap();
    assert_eq!(host.name(), "/run/ldapi");
    assert_eq!(host.as_written(), "%2frun%2fldapi");
}

// Listeners

#[test]
fn tcp_unix_and_npipe_listeners() {
    assert_eq!(
        row("tcp://127.0.0.1:7000").host().unwrap().port(),
        Some(7000)
    );
    assert_eq!(row("tcp://[::1]:7000").host().unwrap().name(), "::1");
    assert_eq!(row("unix:/run/app.sock").path(), "/run/app.sock");
    assert_eq!(row("unix:///run/app.sock").path(), "/run/app.sock");
    assert_eq!(row("npipe:////./pipe/app").path(), "//./pipe/app");
}

// A proxy

#[test]
fn a_proxy_with_a_password_hidden_when_shown() {
    let parsed = row("http://user:s3cret@proxy:8080");
    assert_eq!(parsed.password().as_deref(), Some("s3cret"));
    assert_eq!(parsed.to_string(), "http://user:***@proxy:8080");
    assert_eq!(
        parsed.as_str_with_secrets(),
        "http://user:s3cret@proxy:8080",
        "by a call that says so"
    );
}

// Files, as path addresses

#[test]
fn file_a_windows_drive() {
    let parsed = path_row("file:///C:/x");
    assert_eq!(parsed.to_windows_path().unwrap(), r"C:\x");
    assert_eq!(parsed.to_unix_path().unwrap(), b"/C:/x");
}

#[test]
fn file_a_unc_share() {
    let parsed = path_row("file://server/share/x");
    assert_eq!(parsed.to_windows_path().unwrap(), r"\\server\share\x");
    assert!(parsed.to_unix_path().is_err());
}

#[test]
fn file_a_coded_hash_in_a_name() {
    let parsed = path_row("file:///home/a%23b");
    assert_eq!(parsed.to_unix_path().unwrap(), b"/home/a#b");
    assert_eq!(parsed.fragment(), None);
}

// Stores of files

#[test]
fn hugging_face_with_a_revision() {
    let parsed = path_row("hf://o/n?ref=main");
    assert_eq!(parsed.query(), Some("ref=main"));
    assert_eq!(
        parsed.child("a.bin").unwrap().as_str(),
        "hf://o/n/a.bin?ref=main"
    );
}

#[test]
fn a_folder_in_a_git_repository() {
    let parsed = path_row("git+https://h/o/r.git!/folder");
    assert_eq!(parsed.inner().unwrap().as_str(), "git+https://h/o/r.git");
    let names: Vec<&str> = parsed.components().map(|part| part.as_str()).collect();
    assert_eq!(names, ["o", "r.git!", "folder"]);
}

#[test]
fn s3_and_smb() {
    assert_eq!(path_row("s3://bucket/key").name().unwrap().as_str(), "key");
    assert_eq!(path_row("smb://nas/photos").host(), Some("nas"));
}

// What has no scheme

#[test]
fn no_scheme_is_refused_naming_the_schemes_that_would_do() {
    for text in [
        "/data/app.db",
        "C:\\data\\app.db",
        "host=db1 dbname=app",
        "db1",
    ] {
        let refused = parse(text).unwrap_err();
        let message = refused.to_string();
        for scheme in ["postgres:", "sqlite:", "files:", "vnc:"] {
            assert!(message.contains(scheme), "{text}: {message}");
        }
    }
}
