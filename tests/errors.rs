//! Every error, each made from an address that holds a secret: no message and no `Debug` shows it.

mod support;

extern crate alloc;

use alloc::collections::BTreeSet;

use guamo::connection::{Place, Taken};
use guamo::dialect::{OptionKind, Repeated, Undeclared};
use guamo::{ConnectionString, Dialect, Error, PathUri, Standard};
use support::{Desktop, parse};

const SECRET: &str = "s3cret";

struct Strict;

impl Dialect for Strict {
    fn repeated(&self) -> Repeated {
        Repeated::Refuse
    }
    fn undeclared(&self) -> Undeclared {
        Undeclared::Refuse
    }
    fn option(&self, key: &str) -> OptionKind {
        if key == "known" {
            OptionKind::Plain
        } else {
            OptionKind::Undeclared
        }
    }
}

fn every_error() -> Vec<Error> {
    let s = SECRET;
    let standard = |text: String| ConnectionString::parse(&text, &Standard).unwrap_err();
    let strict = |text: String| ConnectionString::parse(&text, &Strict).unwrap_err();
    let path = |text: String| PathUri::parse(&text).unwrap_err();
    vec![
        standard(format!("{s}pass")),
        parse(&format!("zzz://u:{s}@h")).unwrap_err(),
        ConnectionString::parse(&format!("vnc://:{s}@"), &Desktop).unwrap_err(),
        standard(format!("http://u:{s}@h:{s}")),
        standard(format!("http://u:{s}@[::{s}")),
        standard(format!("http://u:{s}%zz@h")),
        standard(format!("http://u:{s}%FF@h")),
        strict(format!("https://h/?{s}=1")),
        strict(format!("https://h/?known={s}&known={s}")),
        standard(format!("http://u:***@h/?k={s}")),
        path(format!("https://user:{s}@h/x?token={s}")),
        ConnectionString::restore(
            "https://h",
            &[Taken::new(Place::Rest("k".into()), s)],
            &Standard,
        )
        .unwrap_err(),
        PathUri::parse("https://h/")
            .unwrap()
            .child(&format!("{s}/x"))
            .unwrap_err(),
        PathUri::parse("https://h/")
            .unwrap()
            .child(".")
            .unwrap_err(),
        PathUri::parse("https://h/").unwrap().child("").unwrap_err(),
        PathUri::parse("https://h/")
            .unwrap()
            .child(&format!("{s}\t"))
            .unwrap_err(),
        path(format!("https://h/{s}%zz")),
        PathUri::parse(&format!("https://h/{s}"))
            .unwrap()
            .to_unix_path()
            .unwrap_err(),
        PathUri::parse(&format!("file://{s}/x"))
            .unwrap()
            .to_unix_path()
            .unwrap_err(),
        PathUri::from_unix_path(format!("{s}/x").as_bytes()).unwrap_err(),
        PathUri::parse(&format!("file:///{s}"))
            .unwrap()
            .to_windows_path()
            .unwrap_err(),
        PathUri::parse(&format!("file:///{s}%2Fx"))
            .unwrap()
            .to_unix_path()
            .unwrap_err(),
        PathUri::parse(&format!("file:///{s}%00"))
            .unwrap()
            .to_unix_path()
            .unwrap_err(),
        PathUri::parse(&format!("file:///C:/{s}%FF"))
            .unwrap()
            .to_windows_path()
            .unwrap_err(),
    ]
}

#[test]
fn no_error_shows_a_secret_of_the_address() {
    for error in every_error() {
        for shown in [
            error.to_string(),
            format!("{error:?}"),
            format!("{error:#?}"),
        ] {
            assert!(!shown.contains(SECRET), "{shown}");
        }
        let message = error.to_string();
        assert!(
            !message.ends_with('.') && !message.starts_with(char::is_uppercase),
            "{message}"
        );
    }
}

#[test]
fn every_kind_of_error_is_among_them() {
    let kinds: BTreeSet<String> = every_error()
        .iter()
        .map(|error| {
            let debug = format!("{error:?}");
            match error {
                Error::At { problem, .. } => format!("At {problem:?}"),
                Error::Component(_) | Error::Local(_) => debug,
                _ => debug
                    .split([' ', '(', '{'])
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            }
        })
        .collect();
    let expected: BTreeSet<String> = [
        "NoScheme",
        "UnknownScheme",
        "NoHost",
        "At Port",
        "At Bracket",
        "At Escape",
        "At Utf8",
        "At Undeclared",
        "At Repeated",
        "At Marker",
        "Password",
        "NoPlace",
        "Component(Separator)",
        "Component(Dot)",
        "Component(Empty)",
        "Component(Control)",
        "Local(NotFile)",
        "Local(OtherHost)",
        "Local(NotAbsolute)",
        "Local(NoDrive)",
        "Local(EncodedSeparator)",
        "Local(Nul)",
        "Local(NotUnicode)",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(kinds, expected);
}

#[test]
fn an_error_names_the_offset_of_what_is_wrong() {
    let refused = ConnectionString::parse("http://h:99999/", &Standard).unwrap_err();
    assert_eq!(
        refused,
        Error::At {
            at: 9,
            problem: guamo::Problem::Port
        }
    );
    assert_eq!(
        refused.to_string(),
        "a port that is not a number from 0 to 65535 at byte 9"
    );
}
