# Format SQL

`format_sql` lays out a document again to fit a line width:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_format.rs:sample}}
```

```sql
{{#include ../../../output/sql_format.txt}}
```

The arguments of `FormatStyle::new` are the maximum width and the size of an indent. The layout has no
other settings yet. Keywords keep the case you wrote them in, and commas go at the end of a line.

Every comment is kept. Before returning, the formatter parses its own output and checks that it has the
same statements and comments as the input. If that fails, or if a comment has no safe place in the new
layout, you get an error and no output.

SQL that PostgreSQL rejects isn't formatted.

## Print part of a tree

`format_tokens_sql` prints any value from the tree, such as a single expression. A value doesn't carry its
comments, so they are lost, and keywords are printed in upper case if the value was built in code.
