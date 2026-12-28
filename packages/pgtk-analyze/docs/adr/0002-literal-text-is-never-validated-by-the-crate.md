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

## Amendment, 2026-12-28: arrays, composite types and ranges

`BuiltinLiterals` also covers the types that hold values of other types. It finds the same error first as PostgreSQL does, so a value that it isn't sure about makes the whole literal "not checked". That happens for a value of a type that it doesn't know, for a domain with a constraint, and for the elements of a user-defined base type, because the Catalog does not have the character that separates them.

It compares the bounds of PostgreSQL's own range types. A user-defined range can have an operator class with another order, so only its syntax and its bounds are checked.

## Amendment, 2026-12-28: the smaller types

`BuiltinLiterals` also covers the geometric types, `inet`, `cidr`, `macaddr`, `macaddr8`, the bit strings, `bytea`, `pg_lsn`, `tid`, `xid`, `xid8`, `cid`, `pg_snapshot`, `int2vector`, `oidvector`, `pg_ndistinct` and `pg_dependencies`, and it knows that the character types accept every text.

These types stay out: `money`, which depends on the locale, `xml`, which needs an XML parser, the `reg` types, which need a name lookup and can see objects that the Catalog does not have, and the text search types, whose errors are rare.

## Amendment, 2026-12-28: `jsonpath`

`BuiltinLiterals` also covers `jsonpath`. It is a second small parser, because the errors name the token where the parser of PostgreSQL stops. It does not check the regular expression of `like_regex`, unless that one has only characters, dots and simple quantifiers.

## Considered options

- Implement input validation for the common built-in types. Rejected for the first milestones: unbounded work for little value to the known consumers, and the extension point leaves the door open.
