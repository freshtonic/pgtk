//! The built-in literal checks against live servers.
//!
//! Each supported type gets the texts below and many texts made from them with
//! small changes. For each one, the answer of `BuiltinLiterals` has to be that
//! of the input function: the same SQLSTATE, message and DETAIL. An answer of
//! `NotChecked` is allowed, but not often.

mod texts;

use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use pgtk_analyze::{
    AnalyzeError, Analyzer, BuiltinLiterals, DateOrder, GRAMMAR_VERSION, Literal, LiteralValidator,
    LiteralVerdict, Session, Settings, TargetVersion,
};
use pgtk_test_server::Server;
use postgres::{Client, NoTls};
use texts::TYPES;

const VERSIONS: [TargetVersion; 6] = [
    TargetVersion::Pg14,
    TargetVersion::Pg15,
    TargetVersion::Pg16,
    TargetVersion::Pg17,
    TargetVersion::Pg18,
    TargetVersion::Pg19,
];

/// A number that an environment variable can set, for a longer search after a
/// change of the checks: `PG_ANALYZE_LITERALS_CHANGED` for the changed texts of
/// each type, and `PG_ANALYZE_LITERALS_SEED` for other texts.
fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |value| {
        value
            .parse()
            .unwrap_or_else(|_| panic!("{name}={value} is not a number"))
    })
}

/// What differs from session to session: the order of a date that the checks
/// get, and the settings of the server. The checks don't know the time zone or
/// `IntervalStyle`, so they have to agree with each of them.
const SESSIONS: &[(Option<DateOrder>, &str)] = &[
    (
        Some(DateOrder::Mdy),
        "SET datestyle = 'ISO, MDY'; SET timezone = 'America/Los_Angeles'; SET intervalstyle = 'postgres'",
    ),
    (
        Some(DateOrder::Dmy),
        "SET datestyle = 'SQL, DMY'; SET timezone = 'Asia/Kolkata'; SET intervalstyle = 'sql_standard'",
    ),
    (
        Some(DateOrder::Ymd),
        "SET datestyle = 'German, YMD'; SET timezone = 'Europe/Berlin'; SET intervalstyle = 'iso_8601'",
    ),
    (
        None,
        "SET datestyle = 'ISO, DMY'; SET timezone = 'Australia/Sydney'; SET intervalstyle = 'sql_standard'",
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
    let mut random = Random(setting("PG_ANALYZE_LITERALS_SEED", 219));
    let mut texts = seeds
        .iter()
        .map(|seed| (*seed).to_owned())
        .collect::<Vec<_>>();
    for _ in 0..setting("PG_ANALYZE_LITERALS_CHANGED", 500) {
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

/// The input function's answer to each text: `ok`, or its error. A message of
/// `jsonpath` can end in the middle of a character, so the answers are bytes.
fn ask(client: &mut Client, ty: &str, texts: &[String]) -> Vec<String> {
    let rows = client
        .query(
            "SELECT textsend(pgtk_literals.read(t, $1)) FROM unnest($2::text[]) WITH ORDINALITY AS u(t, n) ORDER BY n",
            &[&ty, &texts],
        )
        .expect("ask the server");
    rows.iter()
        .map(|row| String::from_utf8_lossy(row.get(0)).into_owned())
        .collect()
}

const SETUP: &str = r"
CREATE SCHEMA pgtk_literals;
CREATE TYPE pgtk_literals.mood AS ENUM ('sad', 'ok', 'happy day', 'it''s');
CREATE DOMAIN pgtk_literals.code AS varchar(3);
CREATE DOMAIN pgtk_literals.positive AS integer CHECK (VALUE > 0);
CREATE TYPE pgtk_literals.item AS (id integer, name varchar(5), tags text[], day date);
CREATE TYPE pgtk_literals.pair AS (item pgtk_literals.item, code pgtk_literals.code);
CREATE TYPE pgtk_literals.floatrange AS RANGE (subtype = float8);
CREATE FUNCTION pgtk_literals.read(input text, type text) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    state text;
    message text;
    detail text;
    hint text;
BEGIN
    EXECUTE format('SELECT %L::%s', input, type);
    RETURN 'ok';
EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS
        state = RETURNED_SQLSTATE, message = MESSAGE_TEXT, detail = PG_EXCEPTION_DETAIL,
        hint = PG_EXCEPTION_HINT;
    RETURN state || ' ' || message || ' / ' || detail || ' / ' || hint;
END $$;
";

/// Counts the literals that `BuiltinLiterals` does not check.
struct Counting(AtomicUsize);

impl LiteralValidator for Counting {
    fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
        let verdict = BuiltinLiterals.check(literal);
        if verdict == LiteralVerdict::NotChecked {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        verdict
    }
}

#[test]
fn builtin_literals_agree_with_the_server() {
    std::thread::scope(|scope| {
        for version in VERSIONS {
            if version <= GRAMMAR_VERSION {
                std::thread::Builder::new()
                    .name(format!("PostgreSQL {}", version.major()))
                    .spawn_scoped(scope, move || compare(version))
                    .expect("start a thread");
            }
        }
    });
}

fn compare(version: TargetVersion) {
    let server = Server::start_of(version.feature());
    let mut client = Client::connect(&server.create_database("literals"), NoTls).expect("connect");
    client.batch_execute(SETUP).expect("set up");
    let catalog = pgtk_catalog::load(&mut client)
        .expect("load the catalog")
        .catalog;
    let mut differences = String::new();
    for (ty, seeds, alphabet) in TYPES {
        if *ty == "oid8" && version < TargetVersion::Pg19 {
            continue;
        }
        let texts = texts(seeds, alphabet);
        let has_date = ty.starts_with("date") || ty.starts_with('t') && !ty.starts_with("text");
        let sessions = if has_date || ty.starts_with("interval") || ty.ends_with("item") {
            SESSIONS
        } else {
            &SESSIONS[..1]
        };
        for (date_order, setup) in sessions {
            client.batch_execute(setup).expect("set up the session");
            let mut settings = Settings::new(&catalog, version, ["public"]).expect("settings");
            settings.date_order = *date_order;
            let not_checked = Counting(AtomicUsize::new(0));
            let analyzer = Analyzer::new(&catalog, settings).with_literal_validator(&not_checked);
            for (text, expected) in texts.iter().zip(ask(&mut client, ty, &texts)) {
                let before = not_checked.0.load(Ordering::Relaxed);
                let sql = format!("SELECT '{}'::{ty}", text.replace('\'', "''"));
                let answer = match analyzer.analyze_sql(&sql, &[], &Session::new()) {
                    Ok(_) => "ok".to_owned(),
                    Err(AnalyzeError::Diagnostic(d)) => {
                        assert_eq!(d.position, Some(8), "{sql}");
                        let detail = d.detail.unwrap_or_default();
                        let hint = d.hint.unwrap_or_default();
                        format!("{} {} / {detail} / {hint}", d.sqlstate, d.message)
                    }
                    Err(other) => panic!("{sql}: {other}"),
                };
                let unknown = not_checked.0.load(Ordering::Relaxed) > before;
                if answer != expected && !unknown {
                    writeln!(
                        differences,
                        "{sql} with {date_order:?}\n  server: {expected}\n  pgtk:   {answer}"
                    )
                    .expect("write to a string");
                }
            }
            let not_checked = not_checked.0.into_inner();
            // The names of time zones, bounds near each other and, without an
            // order, many dates.
            let part = match (has_date, date_order) {
                // The checks don't know the CHECK of the domain or the
                // operator class of the range.
                _ if ty.ends_with("vector") => 1,
                _ if ["pgtk_literals.positive[]", "pgtk_literals.floatrange"].contains(ty) => 1,
                (false, _) => 10,
                (true, Some(_)) => 5,
                (true, None) => 3,
            };
            if not_checked * part > texts.len() {
                writeln!(
                    differences,
                    "{ty} with {date_order:?}: {not_checked} of {} texts were not checked",
                    texts.len()
                )
                .expect("write to a string");
            }
        }
    }
    assert!(
        differences.is_empty(),
        "PostgreSQL {}:\n{differences}",
        version.major()
    );
}
