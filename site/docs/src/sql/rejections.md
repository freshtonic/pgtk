# Handle a rejection

A rejected statement comes with the error that PostgreSQL would report. pgtk-sql adds an explanation of
its own, which says what was expected and sometimes suggests a fix:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_rejection.rs:sample}}
```

```text
{{#include ../../../output/sql_rejection.txt}}
```

`postgres()` has the code, the message and the position that a PostgreSQL client sees. PostgreSQL counts
the position in characters from 1. The ranges in the explanation are byte offsets into your text, so you
can slice it with them.

The explanation is plain data without colours. To print it in a terminal with the SQL underlined, turn on
the `miette` feature, which makes a `Rejection` a [miette](https://docs.rs/miette) diagnostic.

`SqlParseError` has a second variant, `Fatal`. It means that pgtk-sql couldn't divide the text into
statements because of a bug in pgtk-sql, so please
[report it](https://github.com/freshtonic/pgtk/issues).
