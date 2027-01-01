//! The names that `Plausible` samples (issue #116).
//!
//! The derived sampler avoids the variants that the grammar marks
//! `#[implausible]`: the forms that PostgreSQL's raw parser accepts and a later
//! step always refuses. The grammar keeps them.
//!
//! The test counts the dotted names of four parts or more (`AnyName::Long`),
//! which `DeconstructQualifiedName` refuses. The name of a column can have four
//! parts, so there the limit is one part more (`AnyColumnName`, issue #203).

use std::convert::Infallible;
use std::ops::ControlFlow;

use bumpalo::Bump;
use pgtk_sql::ast::Statement;
use pgtk_sql::ast::ddl::aggregate::CreateAggregateArgLists;
use pgtk_sql::ast::shared::names::{AnyColumnName, AnyName};
use recursa::plausible::{Unstructured, UnstructuredExt};
use recursa::{InArena, TotalVisitor, Visit, VisitBreak, Visitor};

/// The attempts to sample a statement. Few statements name a column in this way.
const ATTEMPTS: usize = 50_000;

/// The bytes that one attempt gives to `Plausible`, as the round trip does.
const ENTROPY_PER_ATTEMPT: usize = 256;

/// The stack of the thread that samples, as the round trip does.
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

/// Samples statements, and returns the long names that they hold.
fn long_names() -> LongNames {
    let mut arena = Bump::new();
    let mut long_names = LongNames::default();
    for attempt in 0..ATTEMPTS {
        arena.reset();
        let sampled =
            Unstructured::new(&entropy(attempt)).arbitrary_in(&mut InArena::new(&arena, ()));
        let Ok::<Statement<'_>, _>(statement) = sampled else {
            continue;
        };
        let _ = statement.visit(&mut long_names);
    }
    long_names
}

#[test]
fn a_sample_holds_no_name_that_postgresql_always_refuses() {
    let found = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(long_names)
        .expect("the sampling thread starts")
        .join()
        .expect("the sampling thread does not panic");
    assert_eq!(
        found.count, 0,
        "a sample holds a name that DeconstructQualifiedName refuses"
    );
    assert_eq!(
        found.longer_columns, 0,
        "a sample holds a column name that makeRangeVarFromNameList refuses"
    );
    assert!(
        found.four_part_columns > 0,
        "`database.schema.table.column` is correct, but {ATTEMPTS} attempts give none"
    );
}

/// Samples aggregate arguments, and counts the values with a `VARIADIC` direct
/// argument.
fn variadic_ordered_set_arguments() -> usize {
    let mut arena = Bump::new();
    let mut count = 0;
    for attempt in 0..1_000 {
        arena.reset();
        let sampled =
            Unstructured::new(&entropy(attempt)).arbitrary_in(&mut InArena::new(&arena, ()));
        if let Ok(CreateAggregateArgLists::Variadic(_)) = sampled {
            count += 1;
        }
    }
    count
}

/// The two `VARIADIC` types of an ordered-set aggregate must be the same, which
/// two samples seldom are. The sampler of the field makes one type for both.
#[test]
fn a_sample_can_hold_variadic_ordered_set_arguments() {
    let found = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(variadic_ordered_set_arguments)
        .expect("the sampling thread starts")
        .join()
        .expect("the sampling thread does not panic");
    assert!(found > 100, "1,000 attempts give only {found}");
}
