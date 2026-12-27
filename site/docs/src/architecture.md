# How the crates fit together

PostgreSQL handles a query in steps, and pgtk follows the first few. The crates split where those steps do:

1. psql turns a script into SQL. pgtk-psql does this, and you can skip it if you have plain SQL.
2. PostgreSQL's parser turns the text into a tree without looking at the database. pgtk-sql does this.
3. PostgreSQL looks up every name in its catalog and works out the types. pgtk-analyze does this with a
   catalog from pgtk-catalog.

PostgreSQL then plans the query and runs it. pgtk stops before that.

The split decides which crate finds an error. A missing comma is found in step 2, so pgtk-sql is enough. A
misspelled column is found in step 3, so you need a catalog.

pgtk-proto isn't part of this chain. It carries the text of a query between a client and a server, and
doesn't read it. A proxy that changes queries uses pgtk-proto for the messages and pgtk-sql for the text.

## No connection after loading

Only pgtk-catalog talks to a database, and only while it loads. The other crates work on values in memory.
You can check queries in a browser, in a CI job or on a laptop without a network.

## The generated grammar

pgtk-sql has no parser code written by hand. Its syntax tree types describe the grammar, and
[Recursa](https://freshtonic.github.io/recursa/) generates the parser, the visitors and the printer from
them. That is why the tree matches the grammar so closely, and also why the first build takes a while.
