//! Pairs of statements for the rules on the "How fingerprints work" page.
// ANCHOR: sample
use pgtk_sql::fingerprint::fingerprint;

fn main() {
    let pairs = [
        ("SELECT CAST(a AS integer) FROM t", "SELECT a::int FROM t"),
        ("SELECT a + (b * c)", "SELECT a + b * c"),
        ("SELECT (a + b) * c", "SELECT a + b * c"),
        ("SELECT a IN (1, 2, 3)", "SELECT a IN ($1)"),
        ("SELECT a IN (b, b)", "SELECT a IN (b)"),
        ("SELECT a IN (1, b, 2)", "SELECT a IN (1, b)"),
        ("SELECT * FROM t", "SELECT * FROM public.t"),
        ("SELECT a::varchar(10)", "SELECT a::varchar(20)"),
    ];
    for (left, right) in pairs {
        let same = fingerprint(left).unwrap() == fingerprint(right).unwrap();
        let answer = if same { "same" } else { "different" };
        println!("{answer:<10} {left:<33} {right}");
    }
}
// ANCHOR_END: sample
