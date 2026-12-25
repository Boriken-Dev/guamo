//! The ten rules of the design, each with tests named for it.

mod support;

use guamo::dialect::{HostRule, KeyCase, OptionKind, Repeated, Undeclared};
use guamo::{ConnectionString, Dialect, Error, LocalError, PathUri, Problem, Standard};
use support::{Desktop, Postgres, Sqlite, parse};

fn uri(text: &str) -> PathUri {
    text.parse().unwrap_or_else(|why| panic!("{text}: {why}"))
}

// Rule 1: a scheme has 2 to 32 characters, `[a-z][a-z0-9+.-]*`, compared without case.

#[test]
fn rule_1_a_scheme_has_two_to_32_characters_and_a_drive_or_a_root_has_none() {
    assert_eq!(guamo::scheme_of("https://x"), Some("https"));
    assert_eq!(guamo::scheme_of("HTTPS://x"), Some("HTTPS"));
    assert_eq!(guamo::scheme_of("git+https://x/y"), Some("git+https"));
    assert_eq!(guamo::scheme_of("x.y-z:rest"), Some("x.y-z"));
    for none in [
        "C:\\x", "D:/x", "/home/x", "1ab:x", "a b:x", ":x", "", "noscheme",
    ] {
        assert_eq!(guamo::scheme_of(none), None, "{none}");
    }
    assert_eq!(
        guamo::scheme_of(&format!("{}:x", "a".repeat(32))).map(str::len),
        Some(32)
    );
    assert_eq!(guamo::scheme_of(&format!("{}:x", "a".repeat(33))), None);
}

#[test]
fn rule_1_a_scheme_is_compared_without_case() {
    let upper = parse("POSTGRES://u@db/app").expect("the resolver matches without case");
    assert_eq!(upper.scheme(), "POSTGRES", "kept as written");
    assert_eq!(upper, parse("postgres://u@db/app").unwrap());
    assert_eq!(uri("HF://o/n"), uri("hf://o/n"));
}

#[test]
fn rule_1_no_scheme_is_refused_naming_the_schemes_that_would_do() {
    for text in ["C:\\data\\app.db", "D:/x", "/home/x", "host", "1db:5432"] {
        let Err(Error::NoScheme { known }) = parse(text) else {
            panic!("{text} has no scheme");
        };
        assert!(known.contains(&"postgres".to_string()) && known.contains(&"sqlite".to_string()));
        let message = Error::NoScheme { known }.to_string();
        assert!(
            message.contains("postgres:") && message.contains("sqlite:"),
            "{message}"
        );
    }
    let Err(Error::UnknownScheme { known }) = parse("mysql://u@db/app") else {
        panic!("mysql has no dialect");
    };
    assert!(known.contains(&"postgres".to_string()));
}

// Rule 2: the dialect says first whether all of the rest is its own; otherwise the fragment is
// cut first, then the query; nothing is normalised.

#[test]
fn rule_2_a_rest_the_dialect_owns_is_neither_cut_nor_decoded() {
    for (text, rest) in [
        ("sqlite:/data/a#b.db", "/data/a#b.db"),
        ("sqlite:/x?y.db", "/x?y.db"),
        ("sqlite:/100%.db", "/100%.db"),
        ("sqlite:file:/x?vfs=memdb", "file:/x?vfs=memdb"),
        ("postgres:host=db1 dbname=app", "host=db1 dbname=app"),
    ] {
        let parsed = parse(text).unwrap_or_else(|why| panic!("{text}: {why}"));
        assert!(parsed.is_opaque(), "{text}");
        assert_eq!(parsed.rest(), rest);
        assert_eq!(parsed.query(), None);
        assert_eq!(parsed.fragment(), None);
        assert_eq!(parsed.to_string(), text);
    }
}

#[test]
fn rule_2_otherwise_the_fragment_is_cut_first_then_the_query() {
    let parsed = ConnectionString::parse("vnc://h/p#frag?view-only", &Desktop).unwrap();
    assert_eq!(parsed.path(), "/p");
    assert_eq!(parsed.query(), None);
    assert_eq!(parsed.fragment().as_deref(), Some("frag?view-only"));
    let parsed = ConnectionString::parse("vnc://h/p?test=off#x", &Desktop).unwrap();
    assert_eq!(parsed.option("test").as_deref(), Some("off"));
    assert_eq!(parsed.fragment().as_deref(), Some("x"));
    let parsed = ConnectionString::parse("vnc://h", &Desktop).unwrap();
    assert_eq!(parsed.fragment(), None);
    let parsed = ConnectionString::parse("vnc://h#", &Desktop).unwrap();
    assert_eq!(parsed.fragment().as_deref(), Some(""));
}

#[test]
fn rule_2_nothing_is_normalised_and_a_key_stays_as_written() {
    let text = "https://Host.Example:443/a/./b/../c?Zeta=1&Alpha=2#F";
    let parsed: ConnectionString = text.parse().unwrap();
    assert_eq!(parsed.as_str_with_secrets(), text);
    assert_eq!(
        parsed.to_string(),
        "https://Host.Example:443/a/./b/../c?Zeta=***&Alpha=***#F"
    );
    assert_eq!(parsed.host().unwrap().name(), "Host.Example");
    let keys: Vec<String> = parsed.options().map(|pair| pair.key().into()).collect();
    assert_eq!(keys, ["Zeta", "Alpha"]);
    assert_eq!(
        parsed.option("zeta"),
        None,
        "as written, a key keeps its case"
    );
}

#[test]
fn rule_2_lowering_a_key_is_a_dialects_choice() {
    let parsed = ConnectionString::parse("vnc://h?IdHash=abc", &Desktop).unwrap();
    assert_eq!(parsed.options().next().unwrap().key(), "idhash");
    assert_eq!(parsed.option("IDHASH").as_deref(), Some("abc"));
    assert_eq!(
        parsed.as_str_with_secrets(),
        "vnc://h?IdHash=abc",
        "the text keeps it"
    );
}

// Rule 3: everything about containment works on decoded components, never on text.

#[test]
fn rule_3_containment_compares_whole_decoded_components() {
    assert!(!uri("file:///a/bc").is_under(&uri("file:///a/b")));
    assert!(uri("file:///a/b/c").is_under(&uri("file:///a/b")));
    assert!(
        uri("file:///a/b").is_under(&uri("file:///a/b")),
        "a place is under itself"
    );
    assert!(
        uri("file:///a/%62/c").is_under(&uri("file:///a/b")),
        "%62 is b"
    );
    assert!(!uri("file:///a").is_under(&uri("file:///a/b")));
    assert!(!uri("https://h/a").is_under(&uri("https://g/a")));
    assert!(!uri("https://h/a").is_under(&uri("http://h/a")));
    assert!(
        uri("https://H/a/b").is_under(&uri("https://h/a")),
        "a host without case"
    );
}

#[test]
fn rule_3_a_dot_dot_however_written_is_not_below() {
    let base = uri("file:///srv/source");
    for way in [
        "../other.txt",
        "%2e%2e/other.txt",
        ".%2E/other.txt",
        "..%2Fother.txt",
        "%2e%2e%5cother.txt",
        "sub%2f..%2f../other.txt",
        "a/../../other.txt",
    ] {
        let below = uri(&format!("file:///srv/source/{way}"));
        assert!(!below.is_under(&base), "{way}");
    }
}

#[test]
fn rule_3_an_encoded_separator_stays_in_its_component() {
    let api = uri("https://h/api/");
    let project = uri("https://h/api/org%2Frepo");
    assert_eq!(
        project.as_str(),
        "https://h/api/org%2Frepo",
        "printed as written"
    );
    let names: Vec<&str> = project.components().map(|part| part.as_str()).collect();
    assert_eq!(names, ["api", "org%2Frepo"], "one component");
    assert!(project.is_under(&api));
    assert!(!uri("https://h/api/..%2Fx").is_under(&api));
    let parsed: ConnectionString = "https://h/api/org%2Frepo".parse().unwrap();
    assert_eq!(parsed.path_as_written(), "/api/org%2Frepo");
}

#[test]
fn rule_3_a_file_address_with_an_encoded_separator_is_no_local_path() {
    assert_eq!(
        uri("file:///srv/a%2Fb").to_unix_path(),
        Err(LocalError::EncodedSeparator.into())
    );
    assert_eq!(
        uri("file:///C:/a%5Cb").to_windows_path(),
        Err(LocalError::EncodedSeparator.into())
    );
    assert_eq!(
        uri("file:///srv/a%5Cb").to_unix_path().unwrap(),
        b"/srv/a\\b",
        "a name on Unix"
    );
}

#[test]
fn rule_3_a_control_character_raw_or_encoded_means_not_below_and_child_refuses_it() {
    let base = uri("file:///srv/source");
    for way in [".%09./x", ".\t./x", "a%0Ab", "a%00", "a%7F", "a%C2%85b"] {
        assert!(
            !uri(&format!("file:///srv/source/{way}")).is_under(&base),
            "{way:?}"
        );
    }
    for name in ["a\tb", "a\nb", "a\u{0}b", "a\u{7f}", "a\u{85}b"] {
        assert!(base.child(name).is_err(), "{name:?}");
    }
}

#[test]
fn rule_3_a_plain_windows_path_is_not_cut_at_a_question_mark_or_a_hash() {
    let base = PathUri::from_windows_path("D:/x").unwrap();
    for plain in ["D:/x/a?/../../y", "D:/x/a#/../../y"] {
        let address = PathUri::from_windows_path(plain).unwrap();
        assert_eq!(address.query(), None, "{plain}");
        assert_eq!(address.fragment(), None, "{plain}");
        assert!(
            address.components().any(|part| part.as_str() == ".."),
            "{plain}: {address}"
        );
        assert!(!address.is_under(&base), "{plain}");
    }
    assert!(
        PathUri::from_windows_path("D:/x/a?b")
            .unwrap()
            .is_under(&base)
    );
}

// Rule 4: `child` adds one component, percent-coded, before the query, and keeps the query.

#[test]
fn rule_4_child_adds_one_coded_component_before_the_query_and_keeps_it() {
    let base = uri("hf://o/n?ref=main");
    assert_eq!(
        base.child("ggml base.bin").unwrap().as_str(),
        "hf://o/n/ggml%20base.bin?ref=main"
    );
    assert_eq!(
        uri("https://h/dist/").child("index.json").unwrap().as_str(),
        "https://h/dist/index.json"
    );
    assert_eq!(uri("https://h").child("a").unwrap().as_str(), "https://h/a");
    assert_eq!(
        uri("https://h/a#top").child("b").unwrap().as_str(),
        "https://h/a/b#top"
    );
    assert_eq!(
        uri("https://h/a").child("100%").unwrap().as_str(),
        "https://h/a/100%25"
    );
}

#[test]
fn rule_4_child_refuses_what_is_not_one_name() {
    use guamo::ComponentError::{Control, Dot, Empty, Separator};
    let base = uri("https://h/");
    for (bad, why) in [
        ("", Empty),
        (".", Dot),
        ("..", Dot),
        ("a/b", Separator),
        ("/", Separator),
        ("a\\b", Separator),
        ("a\u{0}b", Control),
        ("a\tb", Control),
    ] {
        assert_eq!(base.child(bad), Err(Error::Component(why)), "{bad:?}");
    }
}

// Rule 5: a local path is not a URI; it becomes one at the door, and back by one other function.

#[test]
fn rule_5_names_with_hash_question_and_percent_go_there_and_back() {
    let path = b"/home/a#b/c?d/100%/e f";
    let address = PathUri::from_unix_path(path).unwrap();
    assert_eq!(address.as_str(), "file:///home/a%23b/c%3Fd/100%25/e%20f");
    assert_eq!(address.to_unix_path().unwrap(), path);
    let windows = r"C:\data\a#b\c?d\100%";
    let address = PathUri::from_windows_path(windows).unwrap();
    assert_eq!(address.as_str(), "file:///C:/data/a%23b/c%3Fd/100%25");
    assert_eq!(address.to_windows_path().unwrap(), windows);
}

#[test]
fn rule_5_windows_drives_and_unc_paths() {
    for (path, text, back) in [
        (
            r"C:\data\app.db",
            "file:///C:/data/app.db",
            r"C:\data\app.db",
        ),
        (
            "C:/data/app.db",
            "file:///C:/data/app.db",
            r"C:\data\app.db",
        ),
        (r"C:\", "file:///C:/", r"C:\"),
        ("C:", "file:///C:/", r"C:\"),
        (
            r"\\server\share\x",
            "file://server/share/x",
            r"\\server\share\x",
        ),
        (r"\\?\C:\long\x", "file:///C:/long/x", r"C:\long\x"),
        (
            r"\\?\UNC\server\share\x",
            "file://server/share/x",
            r"\\server\share\x",
        ),
        (r"C:\a b\", "file:///C:/a%20b/", r"C:\a b\"),
    ] {
        let address =
            PathUri::from_windows_path(path).unwrap_or_else(|why| panic!("{path}: {why}"));
        assert_eq!(address.as_str(), text, "{path}");
        assert_eq!(address.to_windows_path().unwrap(), back, "{path}");
    }
    for relative in ["x\\y", "\\x", "C:x", "", "\\\\"] {
        assert_eq!(
            PathUri::from_windows_path(relative),
            Err(LocalError::NotAbsolute.into()),
            "{relative:?}"
        );
    }
    assert_eq!(
        uri("file:///srv/x").to_windows_path(),
        Err(LocalError::NoDrive.into())
    );
}

#[test]
fn rule_5_localhost_is_this_computer_and_another_host_is_refused_without_unc() {
    assert_eq!(
        uri("file://localhost/srv/overlays").to_unix_path().unwrap(),
        b"/srv/overlays"
    );
    assert_eq!(
        uri("file://LOCALHOST/C:/x").to_windows_path().unwrap(),
        r"C:\x"
    );
    assert_eq!(
        uri("file://server/share/x").to_unix_path(),
        Err(LocalError::OtherHost.into())
    );
    assert_eq!(
        uri("file://u@localhost/x").to_unix_path(),
        Err(LocalError::OtherHost.into())
    );
    assert_eq!(
        uri("file://localhost:80/x").to_unix_path(),
        Err(LocalError::OtherHost.into())
    );
    assert_eq!(
        uri("https://h/x").to_unix_path(),
        Err(LocalError::NotFile.into())
    );
    assert_eq!(
        uri("file:relative/x").to_unix_path(),
        Err(LocalError::NotAbsolute.into())
    );
}

#[test]
fn rule_5_a_unix_name_that_is_not_utf8_goes_there_and_back_without_loss() {
    let path: &[u8] = b"/srv/caf\xe9/\xff\xfe";
    let address = PathUri::from_unix_path(path).unwrap();
    assert_eq!(address.as_str(), "file:///srv/caf%E9/%FF%FE");
    assert_eq!(address.to_unix_path().unwrap(), path);
    assert_eq!(address.name().unwrap().decode_utf8(), None);
    assert_eq!(
        address.to_windows_path(),
        Err(LocalError::NotUnicode.into())
    );
    assert_eq!(
        PathUri::from_unix_path(b"relative"),
        Err(LocalError::NotAbsolute.into())
    );
    assert_eq!(
        PathUri::from_unix_path(b"/a\0b"),
        Err(LocalError::Nul.into())
    );
}

#[cfg(feature = "std")]
#[test]
fn rule_5_this_systems_path_goes_there_and_back() {
    let path = std::env::temp_dir().join("guamo a#b?c%d").join("e.txt");
    let address = PathUri::from_path(&path).unwrap();
    assert!(address.as_str().starts_with("file:///"), "{address}");
    assert!(
        address.as_str().contains("guamo%20a%23b%3Fc%25d"),
        "{address}"
    );
    assert_eq!(address.to_path().unwrap(), path);
    assert_eq!(
        PathUri::from_path(std::path::Path::new("relative")),
        Err(LocalError::NotAbsolute.into())
    );
}

// Rule 6: to show and to save are two operations.

const SECRET: &str = "s3cret-pass";

#[test]
fn rule_6_shown_a_hidden_value_has_a_marker_and_a_shown_string_does_not_parse() {
    let parsed = parse(&format!(
        "postgres://app:{SECRET}@db/app?password={SECRET}&sslmode=require"
    ))
    .unwrap();
    let shown = parsed.to_string();
    assert_eq!(shown, "postgres://app:***@db/app?password=***&sslmode=***");
    assert!(!format!("{parsed:?}").contains(SECRET));
    assert_eq!(
        parse(&shown).unwrap_err(),
        Error::At {
            at: 15,
            problem: Problem::Marker
        }
    );
    assert!(
        parse("postgres:host=db password=***").is_err(),
        "in a rest the dialect owns too"
    );
    assert!(
        parse("sqlite:/data/***.db").is_ok(),
        "the marker is refused where a value is hidden"
    );
}

#[test]
fn rule_6_saved_there_is_no_marker_and_every_value_taken_is_named_by_key() {
    let text = format!("postgres://app:{SECRET}@db/app?a=1&password={SECRET}&sslmode=require&b=2");
    let parsed = parse(&text).unwrap();
    let saved = parsed.saved(|key| key == "sslmode" || key == "a");
    assert_eq!(saved.text(), "postgres://app@db/app?a=1&sslmode=require");
    assert!(!saved.text().contains(guamo::connection::HIDDEN));
    let taken: Vec<(String, &str)> = saved
        .taken()
        .iter()
        .map(|taken| (format!("{:?}", taken.place()), taken.value()))
        .collect();
    assert_eq!(
        taken,
        [
            ("Password".to_string(), SECRET),
            ("Option(\"password\")".to_string(), SECRET),
            ("Option(\"b\")".to_string(), "2"),
        ]
    );
    assert!(!format!("{saved:?}").contains(SECRET));
    let restored = ConnectionString::restore(saved.text(), saved.taken(), &Postgres).unwrap();
    assert_eq!(restored.password().as_deref(), Some(SECRET));
    assert_eq!(restored.option("password").as_deref(), Some(SECRET));
    assert_eq!(restored.option("b").as_deref(), Some("2"));
    assert_eq!(restored.option("sslmode").as_deref(), Some("require"));
}

#[test]
fn rule_6_a_rest_the_dialect_owns_is_saved_and_restored_by_key() {
    let parsed = parse(&format!(
        "postgres:host=db1 password='{SECRET} x' dbname=app"
    ))
    .unwrap();
    assert_eq!(
        parsed.to_string(),
        "postgres:host=db1 password='***' dbname=app"
    );
    let saved = parsed.saved(|_| true);
    assert_eq!(saved.text(), "postgres:host=db1 password='' dbname=app");
    let restored = ConnectionString::restore(saved.text(), saved.taken(), &Postgres).unwrap();
    assert_eq!(restored, parsed);
}

#[test]
fn rule_6_a_user_alone_is_saved_without_its_at_when_the_password_goes() {
    let parsed: ConnectionString = format!("ws://:{SECRET}@h/x").parse().unwrap();
    let saved = parsed.saved(|_| true);
    assert_eq!(saved.text(), "ws://h/x");
    let restored = ConnectionString::restore(saved.text(), saved.taken(), &Standard).unwrap();
    assert_eq!(restored.password().as_deref(), Some(SECRET));
    assert_eq!(restored.user().as_deref(), Some(""));
}

// Rule 7: what is hidden.

#[test]
fn rule_7_with_a_schema_its_secrets_and_what_it_does_not_declare_are_hidden() {
    let parsed = ConnectionString::parse(
        &format!("vnc://h?api-key={SECRET}&quality=3&engine-pin=abc"),
        &Desktop,
    )
    .unwrap();
    assert_eq!(
        parsed.to_string(),
        "vnc://h?api-key=***&quality=3&engine-pin=***"
    );
    assert_eq!(
        parsed.shown(|key| key.starts_with("engine-") || key == "api-key"),
        "vnc://h?api-key=***&quality=3&engine-pin=abc",
        "a declared secret stays hidden whatever the caller vouches for"
    );
}

#[test]
fn rule_7_with_no_schema_every_value_is_hidden_unless_the_caller_vouches_for_its_key() {
    let parsed: ConnectionString = "https://h/x?a=1&b=2&flag".parse().unwrap();
    assert_eq!(parsed.to_string(), "https://h/x?a=***&b=***&flag");
    assert_eq!(parsed.shown(|key| key == "b"), "https://h/x?a=***&b=2&flag");
}

#[test]
fn rule_7_password_is_hidden_however_it_is_encoded() {
    for key in ["password", "PASSWORD", "pass%77ord", "Pass%57ord"] {
        let parsed: ConnectionString = format!("https://h/?{key}={SECRET}").parse().unwrap();
        assert!(!parsed.shown(|_| true).contains(SECRET), "{key}");
        assert!(!parsed.saved(|_| true).text().contains(SECRET), "{key}");
    }
    let plus = ConnectionString::parse(&format!("vnc://h?pass+word={SECRET}"), &Desktop).unwrap();
    assert!(
        plus.shown(|_| true).contains(SECRET),
        "`pass word` is another key"
    );
}

// Rule 8: the dialect answers once, for a string and for parts alike.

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

#[test]
fn rule_8_whether_a_host_is_needed_is_one_answer_for_a_string_and_for_parts() {
    struct Needs(HostRule);
    impl Dialect for Needs {
        fn host(&self) -> HostRule {
            self.0
        }
    }
    type Parts = fn(guamo::connection::Builder) -> guamo::connection::Builder;
    let cases: [(&str, Parts, [bool; 3]); 4] = [
        ("xy://", |b| b.empty_authority(), [false, false, true]),
        (
            "xy:///COM3",
            |b| b.empty_authority().path("/COM3"),
            [false, true, true],
        ),
        ("xy://h", |b| b.host("h", None), [true, true, true]),
        (
            "xy:/run/a.sock",
            |b| b.path("/run/a.sock"),
            [false, true, true],
        ),
    ];
    for (text, parts, expected) in cases {
        for (rule, ok) in [HostRule::Required, HostRule::UnlessPath, HostRule::Optional]
            .into_iter()
            .zip(expected)
        {
            let dialect = Needs(rule);
            let from_text = ConnectionString::parse(text, &dialect);
            let from_parts = parts(ConnectionString::builder("xy")).build(&dialect);
            assert_eq!(from_text.is_ok(), ok, "{text} under {rule:?}");
            assert_eq!(from_parts.is_ok(), ok, "parts of {text} under {rule:?}");
            if ok {
                assert_eq!(from_parts.unwrap(), from_text.unwrap());
            } else {
                assert_eq!(from_parts.unwrap_err(), Error::NoHost);
            }
        }
    }
}

#[test]
fn rule_8_plus_is_a_space_only_where_the_dialect_says_and_only_in_the_query() {
    let text = "vnc://us+er:a+b@h/p+q?k+ey=a+b#f+g";
    let desktop = ConnectionString::parse(text, &Desktop).unwrap();
    assert_eq!(desktop.option("k ey").as_deref(), Some("a b"));
    assert_eq!(desktop.user().as_deref(), Some("us+er"));
    assert_eq!(desktop.password().as_deref(), Some("a+b"));
    assert_eq!(desktop.path(), "/p+q");
    assert_eq!(desktop.fragment().as_deref(), Some("f+g"));
    let standard: ConnectionString = text.parse().unwrap();
    assert_eq!(standard.option("k+ey").as_deref(), Some("a+b"));
    let built = ConnectionString::builder("vnc")
        .host("h", None)
        .option("k", "a+b c")
        .build(&Desktop)
        .unwrap();
    assert_eq!(built.option("k").as_deref(), Some("a+b c"));
}

#[test]
fn rule_8_a_repeated_option_is_a_list_or_refused() {
    let listed: ConnectionString = "https://h/?test=1&test=2".parse().unwrap();
    assert_eq!(
        listed.option("test"),
        None,
        "no one value for a repeated key"
    );
    assert_eq!(listed.option_values("test"), ["1", "2"]);
    assert_eq!(
        ConnectionString::parse("https://h/?known=1&known=2", &Strict).unwrap_err(),
        Error::At {
            at: 19,
            problem: Problem::Repeated
        }
    );
    let built = ConnectionString::builder("https")
        .host("h", None)
        .option("known", "1")
        .option("known", "2");
    assert!(matches!(
        built.build(&Strict),
        Err(Error::At {
            problem: Problem::Repeated,
            ..
        })
    ));
}

#[test]
fn rule_8_an_undeclared_option_passes_or_is_refused() {
    assert!(ConnectionString::parse("https://h/?other=1", &Standard).is_ok());
    assert_eq!(
        ConnectionString::parse("https://h/?known=1&other=1", &Strict).unwrap_err(),
        Error::At {
            at: 19,
            problem: Problem::Undeclared
        }
    );
    let built = ConnectionString::builder("https")
        .host("h", None)
        .option("other", "1");
    assert!(matches!(
        built.build(&Strict),
        Err(Error::At {
            problem: Problem::Undeclared,
            ..
        })
    ));
}

// Rule 9: the path algebra does no I/O; the host keeps its spelling; an unknown scheme parses.

#[test]
fn rule_9_the_host_keeps_its_spelling_and_is_compared_without_case() {
    let address = uri("HTTPS://Example.ORG:8443/A/b");
    assert_eq!(address.host(), Some("Example.ORG"));
    assert_eq!(address.as_str(), "HTTPS://Example.ORG:8443/A/b");
    assert_eq!(address, uri("https://example.org:8443/A/b"));
    assert_ne!(
        address,
        uri("https://example.org:8443/a/b"),
        "a path keeps its case"
    );
    use std::collections::HashSet;
    let set: HashSet<PathUri> = [address, uri("https://EXAMPLE.org:8443/A/b")]
        .into_iter()
        .collect();
    assert_eq!(set.len(), 1);
}

#[test]
fn rule_9_an_unknown_scheme_parses_and_prints_and_names_no_file_it_reads() {
    let address = uri("never-heard-of+x://h/that/does/not/exist?q#f");
    assert_eq!(
        address.to_string(),
        "never-heard-of+x://h/that/does/not/exist?q#f"
    );
    assert_eq!(address.name().unwrap().as_str(), "exist");
    assert!(
        PathUri::from_unix_path(b"/no/such/file/at/all").is_ok(),
        "no I/O"
    );
}

#[test]
fn rule_9_a_file_inside_an_archive_is_zip_with_the_inner_address_whole() {
    let inner = uri("https://h/a.zip?token=x#y");
    let root = PathUri::archive("zip", &inner).unwrap();
    assert_eq!(root.as_str(), "zip:https://h/a.zip?token=x#y!/");
    let member = root.join("dir/m.txt").unwrap();
    assert_eq!(member.as_str(), "zip:https://h/a.zip?token=x#y!/dir/m.txt");
    assert_eq!(member.inner().unwrap(), inner);
    let names: Vec<&str> = member.components().map(|part| part.as_str()).collect();
    assert_eq!(names, ["dir", "m.txt"]);
    assert!(member.is_under(&root));
    assert_eq!(
        member.parent().unwrap().as_str(),
        "zip:https://h/a.zip?token=x#y!/dir"
    );
    assert_eq!(member.parent().unwrap().parent().unwrap(), root);
    assert_eq!(root.parent(), None);
    assert!(!member.is_under(&PathUri::archive("zip", &uri("https://h/b.zip")).unwrap()));
    let nested = PathUri::archive("zip", &member)
        .unwrap()
        .child("x")
        .unwrap();
    assert_eq!(nested.inner().unwrap(), member);
}

#[test]
fn rule_9_a_password_never_belongs_in_a_path_address() {
    for text in [
        "https://user:s3cret@h/x?token=t",
        "smb://u:@nas/photos",
        "zip:https://u:s3cret@h/a.zip!/m",
        "zip:zip:https://u:s3cret@h/a.zip!/b.zip!/m",
    ] {
        let refused = PathUri::parse(text).unwrap_err();
        assert_eq!(refused, Error::Password, "{text}");
        for shown in [refused.to_string(), format!("{refused:?}")] {
            assert!(
                !shown.contains("user") && !shown.contains("s3cret") && !shown.contains("token"),
                "{shown}"
            );
        }
    }
    assert!(
        PathUri::parse("https://user@h/x").is_ok(),
        "a user alone is no secret"
    );
}

// Rule 10: a listing's key is added component by component, never resolved as a reference.

#[test]
fn rule_10_a_key_is_a_name_never_a_reference() {
    let base = uri("s3://bucket/prefix/?versionId=1");
    for (key, written) in [
        ("a:b", "a%3Ab"),
        ("a?b", "a%3Fb"),
        ("a#b", "a%23b"),
        ("http:", "http%3A"),
        ("~x.y-z_", "~x.y-z_"),
    ] {
        let child = base.child(key).unwrap();
        assert_eq!(
            child.as_str(),
            format!("s3://bucket/prefix/{written}?versionId=1")
        );
        assert_eq!(child.name().unwrap().decode_utf8().as_deref(), Some(key));
        assert_eq!(child.query(), Some("versionId=1"));
        assert!(child.is_under(&base));
    }
    assert!(base.child("//evil").is_err());
    assert!(base.join("a//b").is_err(), "an empty component is no name");
    assert_eq!(
        base.join("a/b/").unwrap().as_str(),
        "s3://bucket/prefix/a/b/?versionId=1"
    );
}

#[test]
fn rule_10_parent_name_and_relative_to_follow_the_components() {
    let address = uri("https://h/a/b/c.txt?r=1");
    assert_eq!(address.name().unwrap().as_str(), "c.txt");
    assert_eq!(address.parent().unwrap().as_str(), "https://h/a/b?r=1");
    assert_eq!(
        uri("https://h/a/b/").parent().unwrap().as_str(),
        "https://h/a"
    );
    assert_eq!(uri("https://h/a").parent().unwrap().as_str(), "https://h/");
    assert_eq!(uri("https://h/").parent(), None);
    assert_eq!(uri("https://h").parent(), None);
    assert_eq!(
        address.relative_to(&uri("https://h/a")).as_deref(),
        Some("b/c.txt")
    );
    assert_eq!(address.relative_to(&uri("https://h/x")), None);
    assert_eq!(
        uri("agent+pipe:a/b").parent().unwrap().as_str(),
        "agent+pipe:a"
    );
}

#[test]
fn key_case_lower_and_as_written_are_the_two_choices() {
    assert_ne!(KeyCase::Lower, KeyCase::AsWritten);
    let parsed = ConnectionString::parse("vnc://h?A=1&a=2", &Desktop).unwrap();
    assert_eq!(parsed.option_values("a"), ["1", "2"]);
    let parsed = ConnectionString::parse("sqlite:/x", &Sqlite).unwrap();
    assert_eq!(parsed.options().count(), 0);
}
