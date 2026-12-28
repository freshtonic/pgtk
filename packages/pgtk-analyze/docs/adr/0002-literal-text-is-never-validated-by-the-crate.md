---
status: accepted
---

# Literal text is not validated by default; a Literal Validator is a caller extension

PostgreSQL runs a type's input function during `parse_analyze` when it coerces an `unknown` literal, so `SELECT 'abc'::int` fails inside analysis. Matching that needs an input parser for every type and depends on session settings such as `DateStyle`. We decided that Analysis never rejects a literal for its text, and instead accepts an optional caller-supplied Literal Validator that does what an input function would. This is the one class of PostgreSQL Diagnostic the crate knowingly does not produce on its own, and the Oracle baseline records those cases as expected divergences rather than bugs.

## Amendment, 2026-12-27: built-in checks that are off by default

The crate now has one Literal Validator of its own, `BuiltinLiterals` ([#219](https://github.com/freshtonic/pgtk/issues/219)). It covers the integers, `oid`, `numeric`, the floats, `boolean`, `uuid`, enums, `json` and `jsonb`: types whose input function reads nothing but the text. The default does not change. Analysis rejects a literal for its text only when the caller gives it a validator, and the baseline of the Oracle harness is the one without a validator.

A built-in check answers "not checked" for a text that it isn't sure about, so it never refuses SQL that PostgreSQL accepts. `tests/literals` compares it with a server of each version.

## Amendment, 2026-12-28: dates and times

`BuiltinLiterals` also covers `date`, `time`, `timestamp` and `interval` ([#245](https://github.com/freshtonic/pgtk/issues/245)), whose input functions read the session:

- The order of the fields is `Settings::date_order`. It is unknown by default, unlike the other Settings, because `initdb` takes it from the locale and so a server often has another one than PostgreSQL's default. With an unknown order, a check rejects a date only when every order does.
- `IntervalStyle` and the time zone only change the answer for a value at the limit of its type. Such a value is not checked, so `Settings` has no field for them.
- The names of time zones come from the files of the server and from `timezone_abbreviations`. The crate has lists of the names that every server knows, and of the names that some servers know. A word on neither list is certainly wrong, unless the server has a set of abbreviations of its own. Any name with punctuation or digits can be a file or a POSIX time zone, so an unknown one is not checked.

Arrays, ranges and composite types stay out for now.

## Considered options

- Implement input validation for the common built-in types. Rejected for the first milestones: unbounded work for little value to the known consumers, and the extension point leaves the door open.
