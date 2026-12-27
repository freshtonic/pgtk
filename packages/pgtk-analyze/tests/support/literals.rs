//! A Literal Validator that asks the Oracle.
//!
//! PostgreSQL gives the text of a literal to the input function of its type
//! while it analyses a statement. Analysis has no input functions, so it
//! accepts each text. With this validator it has PostgreSQL's own, and the
//! harness can tell a difference that is only about the text of a literal
//! from every other difference.

use std::sync::Mutex;

use pgtk_analyze::{Literal, LiteralError, LiteralValidator, LiteralVerdict};
use pgtk_catalog::Builtin;

use super::oracle::{Oracle, OracleOutcome};

/// Asks the session of an [`Oracle`] about each literal.
pub struct OracleLiterals<'o> {
    oracle: Mutex<&'o mut Oracle>,
}

impl<'o> OracleLiterals<'o> {
    pub fn new(oracle: &'o mut Oracle) -> Self {
        Self {
            oracle: Mutex::new(oracle),
        }
    }
}

impl LiteralValidator for OracleLiterals<'_> {
    fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
        let mut oracle = self.oracle.lock().expect("the lock is not poisoned");
        let ty = &literal.catalog[literal.ty];
        if literal.typmod != -1 && literal.ty != literal.catalog.builtin(Builtin::Interval) {
            // A cast would cut the text to the length without an error.
            return match oracle.input_error(literal.text, ty.oid.0, literal.typmod) {
                Ok(None) => LiteralVerdict::Accepted,
                Ok(Some(error)) => LiteralVerdict::Rejected(error),
                Err(_) => LiteralVerdict::NotChecked,
            };
        }
        let name = if literal.typmod == -1 {
            let schema = &literal.catalog[ty.schema].name;
            format!("{}.{}", quoted(schema), quoted(&ty.name))
        } else {
            match oracle.format_type(ty.oid.0, literal.typmod) {
                Ok(name) => name,
                Err(_) => return LiteralVerdict::NotChecked,
            }
        };
        let text = literal.text.replace('\\', "\\\\").replace('\'', "''");
        match oracle.describe(&format!("SELECT E'{text}'::{name}")) {
            Ok(OracleOutcome::Accepted { .. }) => LiteralVerdict::Accepted,
            Ok(OracleOutcome::Rejected(error)) => LiteralVerdict::Rejected(LiteralError {
                sqlstate: error.sqlstate.into(),
                message: error.message,
                detail: error.detail,
                hint: error.hint,
            }),
            Err(_) => LiteralVerdict::NotChecked,
        }
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
