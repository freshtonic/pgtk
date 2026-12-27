//! The plausible sampling mode (issue #116).
//!
//! `SampleMode::Plausible` avoids the variants that the grammar marks
//! `#[implausible]`: the forms that PostgreSQL's raw parser accepts and a later
//! step always refuses. The grammar keeps them, and the default mode, which
//! the round trip (`tests/arbitrary_roundtrip.rs`) uses, still samples them.
//!
//! The test samples statements in both modes from the same bytes and counts
//! the dotted names of four parts or more (`AnyName::Long`), which
//! `DeconstructQualifiedName` refuses. The name of a column can have four parts,
//! so there the limit is one part more (`AnyColumnName`, issue #203).

use std::convert::Infallible;
use std::ops::ControlFlow;

use pgtk_sql::ast::Statement;
use pgtk_sql::ast::shared::names::{AnyColumnName, AnyName};
use recursa::{PrettyConfig, SampleMode, TotalVisitor, Visit, VisitBreak, Visitor};

/// The statements that each mode samples.
const ATTEMPTS: usize = 1_000;

/// The statements for the names of columns, which few statements have.
const COLUMN_ATTEMPTS: usize = 50_000;

/// The bytes that one attempt gives to `Arbitrary`, as the round trip does.
const ENTROPY_PER_ATTEMPT: usize = 256;

/// The stack of the thread that samples and parses, as the round trip does.
const STACK_BYTES: usize = 64 * 1024 * 1024;

/// Counts the dotted names of four parts or more, and the column names of four
/// parts and of more.
#[derive(Default, TotalVisitor)]
#[total_visitor(
    dispatch = [
        pgtk_sql::ast::shared::names::AnyName<'a>,
        pgtk_sql::ast::shared::names::AnyColumnName<'a>,
    ],
    error = std::convert::Infallible,
    event = pgtk_sql::__RecursaVisitEvent,
)]
struct LongNames {
    count: usize,
    four_part_columns: usize,
    longer_columns: usize,
}

impl Visitor<AnyName<'_>> for LongNames {
    type Error = Infallible;

    fn enter(&mut self, node: &AnyName<'_>) -> ControlFlow<VisitBreak<Infallible>> {
        if node.len() > 3 {
            self.count += 1;
        }
        ControlFlow::Continue(())
    }
}

impl Visitor<AnyColumnName<'_>> for LongNames {
    type Error = Infallible;

    fn enter(&mut self, node: &AnyColumnName<'_>) -> ControlFlow<VisitBreak<Infallible>> {
        match node.len() {
            0..=3 => {}
            4 => self.four_part_columns += 1,
            _ => self.longer_columns += 1,
        }
        ControlFlow::Continue(())
    }
}

/// The bytes of one attempt: SplitMix64 from the attempt number.
fn entropy(attempt: usize) -> Vec<u8> {
    let mut state = 0x5047_544b_3131_3600 ^ (attempt as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut bytes = Vec::with_capacity(ENTROPY_PER_ATTEMPT);
    while bytes.len() < ENTROPY_PER_ATTEMPT {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        bytes.extend_from_slice(&z.to_le_bytes());
    }
    bytes.truncate(ENTROPY_PER_ATTEMPT);
    bytes
}

/// Samples `attempts` statements in `mode`, and returns the long names that
/// they hold.
fn long_names(mode: SampleMode, attempts: usize) -> LongNames {
    let adapter = Statement::explorer();
    let config = PrettyConfig::default();
    let mut long_names = LongNames::default();
    for attempt in 0..attempts {
        let Ok(document) = adapter
            .sample_with_mode(&entropy(attempt), mode)
            .expect("the arbitrary feature configures sampling")
        else {
            continue;
        };
        let rendered = document
            .pretty(&config)
            .expect("Statement configures Pretty")
            .rendered;
        let lexed = pgtk_sql::lex(&rendered);
        let mut input = lexed.input();
        let Ok(parsed) = Statement::parse(&mut input) else {
            continue;
        };
        let _ = parsed.ast().visit(&mut long_names);
    }
    long_names
}

fn on_big_stack<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(run)
        .expect("the sampling thread starts")
        .join()
        .expect("the sampling thread does not panic")
}

#[test]
fn the_default_mode_still_samples_long_names() {
    let found = on_big_stack(|| long_names(SampleMode::Exhaustive, ATTEMPTS)).count;
    assert!(
        found > 0,
        "the round trip must keep sampling AnyName::Long, but {ATTEMPTS} samples hold none"
    );
}

#[test]
fn the_plausible_mode_samples_no_long_name() {
    let found = on_big_stack(|| long_names(SampleMode::Plausible, ATTEMPTS)).count;
    assert_eq!(
        found, 0,
        "a plausible sample holds a name that DeconstructQualifiedName refuses"
    );
}

#[test]
fn the_plausible_mode_samples_a_column_name_of_four_parts_and_no_longer_one() {
    let found = on_big_stack(|| long_names(SampleMode::Plausible, COLUMN_ATTEMPTS));
    assert!(
        found.four_part_columns > 0,
        "`database.schema.table.column` is correct, but {COLUMN_ATTEMPTS} plausible samples hold none"
    );
    assert_eq!(
        found.longer_columns, 0,
        "a plausible sample holds a column name that makeRangeVarFromNameList refuses"
    );
}
