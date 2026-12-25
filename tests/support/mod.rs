//! Dialects for the kinds in the table of forms, as a caller would write them, a resolver over
//! them, and a seeded generator for the random tests.

#![allow(dead_code, reason = "each test binary uses part of the support")]

use guamo::dialect::{HostRule, KeyCase, OptionKind, RestValue};
use guamo::{ConnectionString, Dialect, Error};

/// PostgreSQL: a URI after `//`, libpq's `key=value` text otherwise; several hosts, none needed.
pub struct Postgres;

impl Dialect for Postgres {
    fn owns_rest(&self, rest: &str) -> bool {
        !rest.starts_with("//")
    }
    fn host(&self) -> HostRule {
        HostRule::Optional
    }
    fn several_hosts(&self) -> bool {
        true
    }
    fn hidden_in_rest(&self, rest: &str) -> Vec<RestValue> {
        libpq_values(rest)
            .into_iter()
            .filter(|(key, _)| key == "password")
            .map(|(key, range)| RestValue::new(key, range))
            .collect()
    }
}

/// The values of libpq's `key = value` text, by key: a value is a word or `'quoted'`, with
/// `\'` and `\\` escapes. The range of a quoted value is inside its quotes.
pub fn libpq_values(rest: &str) -> Vec<(String, core::ops::Range<usize>)> {
    let bytes = rest.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    let skip = |index: &mut usize| {
        while *index < bytes.len() && bytes[*index].is_ascii_whitespace() {
            *index += 1;
        }
    };
    loop {
        skip(&mut index);
        let key_start = index;
        while index < bytes.len() && bytes[index] != b'=' && !bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let key = rest[key_start..index].to_string();
        skip(&mut index);
        if index >= bytes.len() || bytes[index] != b'=' {
            return found;
        }
        index += 1;
        skip(&mut index);
        let (start, end) = if bytes.get(index) == Some(&b'\'') {
            index += 1;
            let start = index;
            while index < bytes.len() && bytes[index] != b'\'' {
                index += if bytes[index] == b'\\' { 2 } else { 1 };
            }
            let end = index.min(bytes.len());
            index = (index + 1).min(bytes.len());
            (start, end)
        } else {
            let start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            (start, index)
        };
        found.push((key, start..end));
    }
}

/// SQLite: everything after `sqlite:` is the path or SQLite's own URI filename.
pub struct Sqlite;

impl Dialect for Sqlite {
    fn owns_rest(&self, _rest: &str) -> bool {
        true
    }
}

/// A folder of records: everything after `files:` is the path.
pub struct Files;

impl Dialect for Files {
    fn owns_rest(&self, _rest: &str) -> bool {
        true
    }
}

/// A remote desktop with a schema: keys lower-cased, `+` a space, a host unless a path follows.
pub struct Desktop;

impl Dialect for Desktop {
    fn host(&self) -> HostRule {
        HostRule::UnlessPath
    }
    fn key_case(&self) -> KeyCase {
        KeyCase::Lower
    }
    fn plus_is_space(&self) -> bool {
        true
    }
    fn option(&self, key: &str) -> OptionKind {
        match key {
            "view-only" | "quality" | "test" => OptionKind::Plain,
            "api-key" => OptionKind::Secret,
            _ => OptionKind::Undeclared,
        }
    }
}

/// RDP's own `key=type:value&…` form: all of the rest is its own.
pub struct Rdp;

impl Dialect for Rdp {
    fn owns_rest(&self, _rest: &str) -> bool {
        true
    }
}

/// A target with no host: a shell, a pipe, a socket.
pub struct Hostless;

impl Dialect for Hostless {
    fn host(&self) -> HostRule {
        HostRule::Optional
    }
}

/// The schemes of the table of forms, each with its dialect.
pub const FORMS: &[(&str, &dyn Dialect)] = &[
    ("postgres", &Postgres),
    ("postgresql", &Postgres),
    ("sqlite", &Sqlite),
    ("files", &Files),
    ("vnc", &Desktop),
    ("vnc+ws", &Desktop),
    ("ws", &Desktop),
    ("rdp", &Rdp),
    ("shell", &Hostless),
    ("agent+pipe", &Hostless),
    ("ldap", &Hostless),
    ("ldaps", &Hostless),
    ("ldapi", &Hostless),
    ("tcp", &guamo::Standard),
    ("unix", &Hostless),
    ("npipe", &Hostless),
    ("http", &guamo::Standard),
    ("https", &guamo::Standard),
];

/// Reads `text` by the dialect its scheme has in [`FORMS`].
pub fn parse(text: &str) -> Result<ConnectionString, Error> {
    ConnectionString::parse_with(text, FORMS)
}

/// The dialect of `text`'s scheme in [`FORMS`].
pub fn dialect_of(text: &str) -> &'static dyn Dialect {
    let scheme = guamo::scheme_of(text)
        .expect("a scheme")
        .to_ascii_lowercase();
    FORMS
        .iter()
        .find(|(name, _)| *name == scheme)
        .map(|(_, dialect)| *dialect)
        .expect("a dialect in the table")
}

/// `parsed` built again from its decoded parts, by the same dialect.
pub fn rebuilt(parsed: &ConnectionString, dialect: &dyn Dialect) -> ConnectionString {
    let mut builder = ConnectionString::builder(parsed.scheme());
    if parsed.is_opaque() {
        return builder
            .rest(parsed.rest())
            .build(dialect)
            .expect("the rest builds");
    }
    if parsed.has_authority() {
        builder = builder.empty_authority();
    }
    if let Some(user) = parsed.user() {
        builder = builder.user(&user);
    }
    if let Some(password) = parsed.password() {
        builder = builder.password(&password);
    }
    for host in parsed.hosts() {
        builder = builder.host(&host.name(), host.port());
    }
    builder = builder.path(&parsed.path());
    for pair in parsed.options() {
        builder = match pair.value() {
            Some(value) => builder.option(pair.key(), value),
            None => builder.flag(pair.key()),
        };
    }
    if let Some(fragment) = parsed.fragment() {
        builder = builder.fragment(&fragment);
    }
    builder.build(dialect).expect("the parts build")
}

/// Asserts that `a` and `b` have the same decoded parts.
pub fn same_parts(a: &ConnectionString, b: &ConnectionString) {
    let shown = a.to_string();
    assert!(a.scheme().eq_ignore_ascii_case(b.scheme()), "{shown}");
    assert_eq!(a.is_opaque(), b.is_opaque(), "{shown}");
    if a.is_opaque() {
        assert_eq!(a.rest(), b.rest(), "{shown}");
        return;
    }
    assert_eq!(a.user(), b.user(), "{shown}");
    assert_eq!(a.password(), b.password(), "{shown}");
    let hosts = |c: &ConnectionString| {
        c.hosts()
            .map(|h| (h.name().into_owned(), h.port()))
            .collect::<Vec<_>>()
    };
    assert_eq!(hosts(a), hosts(b), "{shown}");
    assert_eq!(a.path(), b.path(), "{shown}");
    let options = |c: &ConnectionString| {
        c.options()
            .map(|p| (p.key().to_string(), p.value().map(str::to_string)))
            .collect::<Vec<_>>()
    };
    assert_eq!(options(a), options(b), "{shown}");
    assert_eq!(a.fragment(), b.fragment(), "{shown}");
}

/// A small generator with a fixed seed (xorshift64*), so a failure is reproduced by its seed.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// A string of up to `max` pieces, each a character an address treats specially, a piece
    /// of one, or any character.
    pub fn address(&mut self, max: usize) -> String {
        const PIECES: &[&str] = &[
            ":",
            "/",
            "//",
            "?",
            "#",
            "&",
            "=",
            "@",
            ":",
            "[",
            "]",
            ",",
            "%",
            "%2",
            "%2F",
            "%2e",
            "%25",
            "%zz",
            "+",
            "!/",
            "..",
            ".",
            "\\",
            "***",
            "a",
            "b",
            "Z",
            "0",
            "9",
            "8080",
            "vnc",
            "sqlite",
            "postgres",
            "file",
            "password",
            "user",
            " ",
            "\t",
            "\u{0}",
            "é",
            "😀",
            "localhost",
            "C:",
            "::1",
        ];
        let mut text = String::new();
        if self.below(4) != 0 {
            text.push_str(
                ["vnc", "sqlite", "postgres", "file", "zip", "x+y.z", "Shell"][self.below(7)],
            );
            text.push(':');
        }
        for _ in 0..self.below(max + 1) {
            if self.below(8) == 0 {
                let code = self.below(0x11_0000) as u32;
                text.push(char::from_u32(code).unwrap_or('?'));
            } else {
                text.push_str(PIECES[self.below(PIECES.len())]);
            }
        }
        text
    }
}
