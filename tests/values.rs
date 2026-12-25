//! The address types are values: sendable, comparable, hashable, and never showing a secret in
//! `Debug`.

use std::collections::HashSet;

use guamo::connection::{Builder, Place, Saved, Taken};
use guamo::{ConnectionString, Error, PathUri, Standard};

const SECRET: &str = "s3cret";

#[test]
fn the_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ConnectionString>();
    assert_send_sync::<PathUri>();
    assert_send_sync::<Error>();
    assert_send_sync::<Builder>();
    assert_send_sync::<Saved>();
    assert_send_sync::<Taken>();
}

#[test]
fn equal_spellings_are_equal_and_hash_equal() {
    let a: ConnectionString = "HTTP://h/x?a=1".parse().unwrap();
    let b: ConnectionString = "http://h/x?a=1".parse().unwrap();
    let c: ConnectionString = "http://h/x?a=2".parse().unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    let set: HashSet<ConnectionString> = [a, b, c].into_iter().collect();
    assert_eq!(set.len(), 2);
}

#[test]
fn a_path_address_reads_back_from_its_display() {
    for text in [
        "file:///C:/x",
        "zip:https://h/a.zip?t=1!/m",
        "s3://b/k?versionId=2#f",
        "x+y:rootless/a",
    ] {
        let parsed: PathUri = text.parse().unwrap();
        assert_eq!(parsed.to_string().parse::<PathUri>().unwrap(), parsed);
    }
}

#[test]
fn a_connection_string_with_nothing_hidden_reads_back_from_its_display() {
    for text in ["vnc://h:5900/x#f", "shell-x://h", "sqlite-x://u@h/p"] {
        let parsed: ConnectionString = text.parse().unwrap();
        assert_eq!(
            parsed.to_string().parse::<ConnectionString>().unwrap(),
            parsed
        );
    }
}

#[test]
fn debug_never_shows_a_secret() {
    let parsed: ConnectionString = format!("http://u:{SECRET}@h/?k={SECRET}").parse().unwrap();
    let builder = ConnectionString::builder("http")
        .password(SECRET)
        .option("k", SECRET)
        .rest(SECRET);
    let saved = parsed.saved(|_| false);
    let taken = Taken::new(Place::Password, SECRET);
    let pairs: Vec<String> = parsed.options().map(|pair| format!("{pair:?}")).collect();
    for shown in [
        format!("{parsed:?}"),
        format!("{parsed:#?}"),
        format!("{builder:?}"),
        format!("{saved:?}"),
        format!("{taken:?}"),
        pairs.join(","),
    ] {
        assert!(!shown.contains(SECRET), "{shown}");
    }
    let built = builder.rest("//h").build(&Standard).unwrap();
    assert!(!format!("{built:?}").contains(SECRET));
}
