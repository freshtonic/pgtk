# Notes

Things to do later, outside the current slices.

## Upstream the corpus gaps to PostgreSQL

When pgtk-analyze is complete, analyse the changes pgtk-sql needed to support
it. `docs/upstream-work.md` lists them as they were requested; the pgtk-sql
history holds the fixes. Each of them was a form gram.y accepts that pgtk-sql
did not parse, or parsed differently, and that no statement in PostgreSQL's
regression corpus exercised, because pgtk-sql's differential tests run that
corpus against `raw_parser`. The list is therefore a list of syntax the
corpus does not cover. Turn it into regression test additions and submit
them upstream to PostgreSQL as a patch.

## Target Versions after 17 and below 17

ADR 0005 lets the Target Version be 14 through 19. The Oracle harness
measures each of them against a server of that version.

- Target Versions 18 and 19 have rules of their own where the analysis changed
  after 17 (#216, #217). No known divergence of 18 or 19 comes from a 17 rule.

## Reject syntax newer than the Target Version

When the Grammar Version is newer than the Target Version, Analysis rejects
each construct the Target Version cannot lex or parse, from pgtk-sql's Minimum
Version (ADR 0005). One gap remains:

- `analyze_sql` checks the Minimum Version on the parse that Analysis reads;
  `analyze`, which takes the parse from the caller, does not check. To check
  there too, lex `source` for the lexical part, then drop the subquery-alias
  check in `subquery_ref`, which the Minimum Version covers.
