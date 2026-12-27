//! The built-in literal checks against live servers.
//!
//! Each supported type gets the texts below and many texts made from them with
//! small changes. For each one, the answer of `BuiltinLiterals` has to be that
//! of the input function: the same SQLSTATE, message and DETAIL. An answer of
//! `NotChecked` is allowed, but not often.

use std::fmt::Write as _;

use pgtk_analyze::{
    AnalyzeError, Analyzer, BuiltinLiterals, GRAMMAR_VERSION, Literal, LiteralValidator,
    LiteralVerdict, Session, Settings, TargetVersion,
};
use pgtk_test_server::Server;
use postgres::{Client, NoTls};

const VERSIONS: [TargetVersion; 6] = [
    TargetVersion::Pg14,
    TargetVersion::Pg15,
    TargetVersion::Pg16,
    TargetVersion::Pg17,
    TargetVersion::Pg18,
    TargetVersion::Pg19,
];

/// The changed texts of each type.
const CHANGED: usize = 1000;

const INTEGERS: &[&str] = &[
    "",
    " ",
    "0",
    "-0",
    "+7",
    " 42 ",
    "\t42\n",
    "4 2",
    "- 1",
    "--1",
    "abc",
    "1.5",
    "1e3",
    "32767",
    "32768",
    "-32768",
    "-32769",
    "32768x",
    "99999",
    "99999x",
    "327680",
    "32769x",
    "2147483647",
    "2147483648",
    "-2147483648",
    "-2147483649",
    "2147483650x",
    "21474836480",
    "4294967295",
    "4294967296",
    "-4294967295",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "-9223372036854775809",
    "18446744073709551615",
    "18446744073709551616",
    "-18446744073709551615",
    "0x1F",
    "0X1f",
    "0x",
    "0x_1",
    "0x1_",
    "0xG",
    "-0x8000",
    "-0x8001",
    "0x8000",
    "0x7FFFFFFF",
    "0x80000000",
    "-0x80000000",
    "0x7FFFFFFFFFFFFFFF",
    "0x8000000000000000",
    "0xFFFFFFFFF",
    "0o17",
    "0o18",
    "0b101",
    "0b2",
    "010",
    "08",
    "09x",
    "1_000",
    "_1",
    "1_",
    "1__0",
    "0_1",
];
const NUMERICS: &[&str] = &[
    "",
    ".",
    ".5",
    "5.",
    "-.5",
    "1.2.3",
    "1 2",
    "NaN",
    "nan ",
    "+NaN",
    "-NaN",
    "inf",
    "-inf",
    "+Infinity",
    "infinit",
    "Infinityx",
    "1e5",
    "1e",
    "1e+",
    "1e-5",
    "1e 5",
    "1e+ 5",
    "1e5.5",
    "1e131071",
    "1e131072",
    "9e131071",
    "0.1e131073",
    "0e999999",
    "1e1073741822",
    "1e1073741823",
    "1e1073741824",
    "1e99999999999999999999",
    "1e99999999999999999999x",
    "1e-16383",
    "1e-16384",
    "0e-16384",
    "1e-1073741823",
    "0x1F",
    "0xg",
    "0x",
    "0b102",
    "1_000.000_1",
    "1_.5",
    "1._5",
    "1.5_",
    "1_e5",
    "1e1_0",
    "1e_1",
    "0.0_1",
    "00001.10",
    "1.5abc",
    "0x_F",
    "-0x_F_",
    "_1",
];
const FLOATS: &[&str] = &[
    "",
    " ",
    ".",
    ".5",
    "5.",
    "-5.e3",
    "1e",
    "1e+",
    "1ex",
    "1e5",
    "NaN",
    "nan",
    "-nan",
    "+NaN x",
    "infinity",
    "-inf",
    "INF ",
    "infx",
    "1e38",
    "1e39",
    "-1e39",
    " 1e39 ",
    "1e39x",
    "1e-45",
    "1e-46",
    "1e-50 ",
    "1e308",
    "1e309",
    "-1e309",
    "1e309 x",
    "1e-323",
    "1e-324",
    "1e-400",
    "0e-400",
    "0e400",
    "1 2",
    "1_0",
    "0x",
    "0xg",
    "1.5abc",
    "3.4028235e38",
    "3.4028236e38",
    "1.7976931348623157e308",
    "1.7976931348623159e308",
    "nanx",
    "5 . 0",
    "  - 3.0",
];
const BOOLEANS: &[&str] = &[
    "",
    " ",
    "t",
    "TRUE",
    " tru ",
    "truex",
    "f",
    "fals",
    "y",
    "ye",
    "yes",
    "yess",
    "n",
    "no",
    "o",
    "on",
    "of",
    "off",
    "offf",
    "1",
    "0",
    "01",
    "11",
    "\ttrue\n",
    "true false",
    "é",
];
const UUIDS: &[&str] = &[
    "",
    "11111111-1111-1111-1111-111111111111",
    "{11111111-1111-1111-1111-111111111111}",
    "{11111111-1111-1111-1111-111111111111",
    "11111111-1111-1111-1111-111111111111}",
    "1111-1111-1111-1111-1111-1111-1111-1111",
    "11111111111111111111111111111111",
    "11+11111111111111111111111111111",
    "AbCdEf01-1111-1111-1111-11111111111",
    " 1111",
    "11111111-1111-1111-1111-111111111111 ",
    "1-1111111-1111-1111-1111-111111111111",
];
const JSONS: &[&str] = &[
    "",
    " ",
    "1",
    "-1",
    "-",
    "01",
    "1.",
    "1.5e",
    "1e+5",
    "1e131072",
    "[1e131072",
    "[1e131072]x",
    "1f2",
    "true",
    "tru",
    "TRUE",
    "null",
    "false ",
    "truee",
    "\"\"",
    "\"abc",
    "\"a\nb\"",
    "\"\\n\"",
    "\"\\v\"",
    "\"\\",
    "\"\\u\"",
    "\"\\u00g\"",
    "\"\\u00é\"",
    "\"\\u00",
    "\"\\u0000\"",
    "\"\\u0045\"",
    "\"\\ud83d\\ude04\"",
    "\"\\ud83d\"",
    "\"\\ud83d\\ud83d\"",
    "\"\\ude04\"",
    "\"\\ud83dX\"",
    "\"\\ud83d\\n\"",
    "\"\\ud83d\u{1}\"",
    "\"\\ud83d\\u0041\"",
    "\"\\é\"",
    "\"é\"",
    "é",
    "[]",
    "[1,]",
    "[1",
    "[1 2]",
    "[1}",
    "[,",
    "{}",
    "{",
    "{\"a\"}",
    "{\"a\":}",
    "{\"a\":1,}",
    "{\"a\":1 \"b\"",
    "{a:1}",
    "{\"a\":1,\"b\":[true,{\"c\":null}]}",
    "{\"a\":1}}",
    "{1:1}",
    "{\"a\",1}",
    "[[1],[2]",
    "'a'",
    "{\"abc\":1:2}",
    "[1,2]]",
    "$",
    "a b",
    " { \"a\" : [ 1.0 , -2e-3 ] } ",
];

/// Each type with the characters that a change can put into a text.
const TYPES: &[(&str, &[&str], &str)] = &[
    ("smallint", INTEGERS, "0123456789 +-_xXobaF."),
    ("integer", INTEGERS, "0123456789 +-_xXobaF."),
    ("bigint", INTEGERS, "0123456789 +-_xXobaF."),
    ("oid", INTEGERS, "0123456789 +-_xXobaF."),
    ("numeric", NUMERICS, "0123456789 +-_eExXob.fNn"),
    ("real", FLOATS, "0123456789 +-_eEx.fNina"),
    ("double precision", FLOATS, "0123456789 +-_eEx.fNina"),
    ("boolean", BOOLEANS, "truefalsyno01TFYN "),
    ("uuid", UUIDS, "01aF-{} g"),
    ("json", JSONS, "{}[]:,\"\\u0dD8Cc1e.- \ntné"),
    ("jsonb", JSONS, "{}[]:,\"\\u0dD8Cc1e.- \ntné"),
    (
        "pgtk_literals.mood",
        &["sad", "ok", "happy day", "", "Sad", " sad", "it's"],
        "sadok '",
    ),
];

/// A small generator with a fixed seed, so that each run makes the same texts.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((z ^ (z >> 31)) % limit as u64).expect("below a usize")
    }
}

fn texts(seeds: &[&str], alphabet: &str) -> Vec<String> {
    let alphabet = alphabet.chars().collect::<Vec<_>>();
    let mut random = Random(219);
    let mut texts = seeds
        .iter()
        .map(|seed| (*seed).to_owned())
        .collect::<Vec<_>>();
    for _ in 0..CHANGED {
        let mut text = seeds[random.below(seeds.len())].chars().collect::<Vec<_>>();
        for _ in 0..=random.below(3) {
            let at = random.below(text.len() + 1);
            let new = alphabet[random.below(alphabet.len())];
            match random.below(3) {
                0 => text.insert(at, new),
                1 if at < text.len() => text[at] = new,
                _ if at < text.len() => drop(text.remove(at)),
                _ => text.push(new),
            }
        }
        texts.push(text.into_iter().collect());
    }
    texts
}

/// The input function's answer to each text: `ok`, or its error.
fn ask(client: &mut Client, ty: &str, texts: &[String]) -> Vec<String> {
    let rows = client
        .query(
            "SELECT pgtk_literals.read(t, $1) FROM unnest($2::text[]) WITH ORDINALITY AS u(t, n) ORDER BY n",
            &[&ty, &texts],
        )
        .expect("ask the server");
    rows.iter().map(|row| row.get(0)).collect()
}

const SETUP: &str = r"
CREATE SCHEMA pgtk_literals;
CREATE TYPE pgtk_literals.mood AS ENUM ('sad', 'ok', 'happy day', 'it''s');
CREATE FUNCTION pgtk_literals.read(input text, type text) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    state text;
    message text;
    detail text;
BEGIN
    EXECUTE format('SELECT %L::%s', input, type);
    RETURN 'ok';
EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS
        state = RETURNED_SQLSTATE, message = MESSAGE_TEXT, detail = PG_EXCEPTION_DETAIL;
    RETURN state || ' ' || message || ' / ' || detail;
END $$;
";

/// Counts the literals that `BuiltinLiterals` does not check.
struct Counting(std::sync::atomic::AtomicUsize);

impl LiteralValidator for Counting {
    fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
        let verdict = BuiltinLiterals.check(literal);
        if verdict == LiteralVerdict::NotChecked {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        verdict
    }
}

#[test]
fn builtin_literals_agree_with_the_server() {
    for version in VERSIONS {
        if version > GRAMMAR_VERSION {
            continue;
        }
        let server = Server::start_of(version.feature());
        let mut client =
            Client::connect(&server.create_database("literals"), NoTls).expect("connect");
        client.batch_execute(SETUP).expect("set up");
        let catalog = pgtk_catalog::load(&mut client)
            .expect("load the catalog")
            .catalog;
        let settings = Settings::new(&catalog, version, ["public"]).expect("settings");
        let mut differences = String::new();
        for (ty, seeds, alphabet) in TYPES {
            let texts = texts(seeds, alphabet);
            let not_checked = Counting(std::sync::atomic::AtomicUsize::new(0));
            let analyzer =
                Analyzer::new(&catalog, settings.clone()).with_literal_validator(&not_checked);
            for (text, expected) in texts.iter().zip(ask(&mut client, ty, &texts)) {
                let before = not_checked.0.load(std::sync::atomic::Ordering::Relaxed);
                let sql = format!("SELECT '{}'::{ty}", text.replace('\'', "''"));
                let answer = match analyzer.analyze_sql(&sql, &[], &Session::new()) {
                    Ok(_) => "ok".to_owned(),
                    Err(AnalyzeError::Diagnostic(d)) => {
                        assert_eq!(d.position, Some(8), "{sql}");
                        let detail = d.detail.unwrap_or_default();
                        format!("{} {} / {detail}", d.sqlstate, d.message)
                    }
                    Err(other) => panic!("{sql}: {other}"),
                };
                let unknown = not_checked.0.load(std::sync::atomic::Ordering::Relaxed) > before;
                if answer != expected && !unknown {
                    writeln!(
                        differences,
                        "{sql}\n  server: {expected}\n  pgtk:   {answer}"
                    )
                    .expect("write to a string");
                }
            }
            let not_checked = not_checked.0.into_inner();
            assert!(
                not_checked * 20 < texts.len(),
                "{ty}: {not_checked} of {} texts were not checked",
                texts.len()
            );
        }
        assert!(
            differences.is_empty(),
            "PostgreSQL {}:\n{differences}",
            version.major()
        );
    }
}
