---
status: accepted
---

# Literal text is not validated by default; a Literal Validator is a caller extension

PostgreSQL runs a type's input function during `parse_analyze` when it coerces an `unknown` literal, so `SELECT 'abc'::int` fails inside analysis. Matching that needs an input parser for every type and depends on session settings such as `DateStyle`. We decided that Analysis never rejects a literal for its text, and instead accepts an optional caller-supplied Literal Validator that does what an input function would. This is the one class of PostgreSQL Diagnostic the crate knowingly does not produce on its own, and the Oracle baseline records those cases as expected divergences rather than bugs.

## Amendment, 2026-12-27: built-in checks that are off by default

The crate now has one Literal Validator of its own, `BuiltinLiterals` ([#219](https://github.com/freshtonic/pgtk/issues/219)). It covers the integers, `oid`, `numeric`, the floats, `boolean`, `uuid`, enums, `json` and `jsonb`: types whose input function reads nothing but the text. The default does not change. Analysis rejects a literal for its text only when the caller gives it a validator, and the baseline of the Oracle harness is the one without a validator.

A built-in check answers "not checked" for a text that it isn't sure about, so it never refuses SQL that PostgreSQL accepts. `tests/literals.rs` compares it with a server of each version.

Dates, times, intervals, arrays, ranges and composite types stay out for now. The date and time types depend on `DateStyle`, `IntervalStyle` and the time zone.

## Considered options

- Implement input validation for the common built-in types. Rejected for the first milestones: unbounded work for little value to the known consumers, and the extension point leaves the door open.
