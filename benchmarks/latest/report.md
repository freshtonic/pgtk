# Parser benchmark: pgtk-sql-v0.4.0

- **Run:** 2026-12-07T14:53:03Z, 31 timed rounds after one warm-up round
- **Commit:** [`fef76b75`](https://github.com/freshtonic/pgtk/commit/fef76b75f5320c8e488c8225806af46ddd01bf1b)
- **Machine:** AMD EPYC 7763 64-Core Processor, 4 cores, Ubuntu 26.04.1 LTS
- **Runner:** GitHub Actions runner GitHub Actions 1000009887 (Linux/X64, image ubuntu26 20261129.15.1) ([run](https://github.com/freshtonic/pgtk/actions/runs/47844612561))
- **Rust:** `rustc 1.99.0 (b940084d7 2026-09-28)`
- **Versions:** pgtk-sql 0.4.0 (target version pg18), PostgreSQL 18.6 (pgtk-oracle), pg_query 18.1.0 (libpg_query of PostgreSQL 18.6), sqlparser 0.64.0
- **Corpus:** the frozen PostgreSQL 17.9 regression corpus (`src/test/regress/sql`), one statement per call: 43,474 items, of which PostgreSQL accepts **43,122** (3.56 MiB). This is the full corpus.

Shared runners are noisy. Compare the engines of this run with each other, not the absolute numbers of two runs. Each round is one pass over every corpus file with every engine, in an order that rotates from round to round; a row gives the median round and the spread of the rounds.

## Full corpus

pgtk-sql, its flat AST, PostgreSQL and pg_query parse **all 43,122 statements** that PostgreSQL accepts. Before it times anything, the bench checks that they accept exactly the same statements as PostgreSQL. sqlparser accepts only a part of the corpus, so its row is timed on its own accepted subset and does not compare with the others: the chart hatches its bar, and its relative time is left out.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 100% | 176.90 ms | 176.29–178.09 ms (±0.5%) | 174.33–186.15 ms | 20.1 MiB/s | 1.00× |
| pgtk-sql (flat AST) | 100% | 188.33 ms | 187.69–188.76 ms (±0.3%) | 186.73–196.96 ms | 18.9 MiB/s | 1.06× |
| PostgreSQL 18.6 | 100% | 84.19 ms | 84.00–84.41 ms (±0.2%) | 83.15–86.86 ms | 42.3 MiB/s | 0.48× |
| pg_query.rs | 100% | 415.06 ms | 413.99–416.26 ms (±0.3%) | 412.72–430.85 ms | 8.6 MiB/s | 2.35× |
| pg_query.rs (raw parse) | 100% | 73.04 ms | 72.88–73.14 ms (±0.2%) | 72.66–73.85 ms | 48.8 MiB/s | 0.41× |
| sqlparser-rs (partial) | 91.8% (39,587 of 43,122) | 291.43 ms | 290.84–292.47 ms (±0.3%) | 289.93–323.49 ms | 11.1 MiB/s | n/a (own subset) |

![Throughput on the full corpus](full-corpus.svg)

## Head to head

All engines on the statements that every engine accepts, sqlparser among them: 39,587 of 43,122 statements (91.8%). This is the like-for-like comparison with sqlparser.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 91.8% (39,587 of 43,122) | 160.87 ms | 160.24–161.47 ms (±0.4%) | 159.60–171.14 ms | 20.1 MiB/s | 1.00× |
| pgtk-sql (flat AST) | 91.8% (39,587 of 43,122) | 171.87 ms | 171.56–172.86 ms (±0.4%) | 169.98–186.69 ms | 18.8 MiB/s | 1.07× |
| PostgreSQL 18.6 | 91.8% (39,587 of 43,122) | 76.92 ms | 76.75–77.20 ms (±0.3%) | 76.39–78.09 ms | 42.1 MiB/s | 0.48× |
| pg_query.rs | 91.8% (39,587 of 43,122) | 385.99 ms | 385.23–386.76 ms (±0.2%) | 383.44–403.10 ms | 8.4 MiB/s | 2.40× |
| pg_query.rs (raw parse) | 91.8% (39,587 of 43,122) | 68.40 ms | 68.25–68.68 ms (±0.3%) | 67.83–70.75 ms | 47.3 MiB/s | 0.43× |
| sqlparser-rs | 91.8% (39,587 of 43,122) | 291.43 ms | 290.84–292.47 ms (±0.3%) | 289.93–323.49 ms | 11.1 MiB/s | 1.81× |

![Throughput on the shared subset](head-to-head.svg)

## Where sqlparser fails

Of the 43,122 statements of the full corpus, sqlparser accepts 39,587 (91.8%), rejects 3,535 and panics on 0. It also accepts 30 statements that PostgreSQL rejects. The corpus files where it rejects or panics on a statement:

<details>
<summary>144 corpus files</summary>

| Corpus file | Statements | Rejected | Panicked | sqlparser coverage |
|---|--:|--:|--:|--:|
| `publication` | 646 | 279 | 0 | 56.8% |
| `sqljson_queryfuncs` | 299 | 182 | 0 | 39.1% |
| `foreign_data` | 526 | 150 | 0 | 71.5% |
| `stats_ext` | 811 | 144 | 0 | 82.2% |
| `xml` | 250 | 113 | 0 | 54.8% |
| `alter_table` | 1,651 | 109 | 0 | 93.4% |
| `domain` | 461 | 107 | 0 | 76.8% |
| `subscription` | 155 | 103 | 0 | 33.5% |
| `privileges` | 1,216 | 93 | 0 | 92.4% |
| `sqljson` | 214 | 90 | 0 | 57.9% |
| `vacuum` | 291 | 87 | 0 | 70.1% |
| `event_trigger` | 229 | 86 | 0 | 62.4% |
| `create_index` | 606 | 85 | 0 | 86.0% |
| `window` | 378 | 80 | 0 | 78.8% |
| `tablespace` | 200 | 72 | 0 | 64.0% |
| `sqljson_jsontable` | 113 | 61 | 0 | 46.0% |
| `triggers` | 1,043 | 61 | 0 | 94.2% |
| `alter_generic` | 331 | 60 | 0 | 81.9% |
| `jsonb` | 855 | 58 | 0 | 93.2% |
| `plpgsql` | 941 | 57 | 0 | 93.9% |
| `drop_if_exists` | 161 | 52 | 0 | 67.7% |
| `arrays` | 483 | 48 | 0 | 90.1% |
| `portals` | 349 | 45 | 0 | 87.1% |
| `indexing` | 560 | 44 | 0 | 92.1% |
| `with` | 304 | 42 | 0 | 86.2% |
| `create_am` | 138 | 41 | 0 | 70.3% |
| `alter_operator` | 65 | 39 | 0 | 40.0% |
| `conversion` | 63 | 39 | 0 | 38.1% |
| `create_table_like` | 144 | 36 | 0 | 75.0% |
| `foreign_key` | 1,151 | 36 | 0 | 96.9% |
| `sequence` | 260 | 35 | 0 | 86.5% |
| `insert` | 387 | 33 | 0 | 91.5% |
| `rowtypes` | 237 | 32 | 0 | 86.5% |
| `create_procedure` | 107 | 28 | 0 | 73.8% |
| `identity` | 270 | 28 | 0 | 89.6% |
| `rangefuncs` | 428 | 28 | 0 | 93.5% |
| `copy2` | 198 | 27 | 0 | 86.4% |
| `insert_conflict` | 257 | 27 | 0 | 89.5% |
| `create_operator` | 88 | 25 | 0 | 71.6% |
| `cluster` | 204 | 24 | 0 | 88.2% |
| `strings` | 437 | 24 | 0 | 94.5% |
| `updatable_views` | 1,100 | 23 | 0 | 97.9% |
| `constraints` | 315 | 22 | 0 | 93.0% |
| `compression` | 87 | 20 | 0 | 77.0% |
| `json` | 406 | 20 | 0 | 95.1% |
| `matview` | 179 | 19 | 0 | 89.4% |
| `create_schema` | 27 | 18 | 0 | 33.3% |
| `merge` | 563 | 18 | 0 | 96.8% |
| `polymorphism` | 423 | 18 | 0 | 95.7% |
| `create_aggregate` | 59 | 17 | 0 | 71.2% |
| `reindex_catalog` | 20 | 17 | 0 | 15.0% |
| `select_into` | 67 | 17 | 0 | 74.6% |
| `transactions` | 433 | 17 | 0 | 96.1% |
| `tuplesort` | 103 | 16 | 0 | 84.5% |
| `prepared_xacts` | 83 | 15 | 0 | 81.9% |
| `tsdicts` | 126 | 15 | 0 | 88.1% |
| `copy` | 77 | 14 | 0 | 81.8% |
| `object_address` | 81 | 14 | 0 | 82.7% |
| `rules` | 618 | 14 | 0 | 97.7% |
| `temp` | 161 | 14 | 0 | 91.3% |
| `test_setup` | 60 | 14 | 0 | 76.7% |
| `text` | 73 | 14 | 0 | 80.8% |
| `tsearch` | 408 | 14 | 0 | 96.6% |
| `create_table` | 323 | 13 | 0 | 96.0% |
| `misc_functions` | 112 | 12 | 0 | 89.3% |
| `dependency` | 62 | 11 | 0 | 82.3% |
| `groupingsets` | 171 | 11 | 0 | 93.6% |
| `partition_prune` | 697 | 11 | 0 | 98.4% |
| `typed_table` | 28 | 11 | 0 | 60.7% |
| `create_misc` | 88 | 9 | 0 | 89.8% |
| `partition_info` | 73 | 9 | 0 | 87.7% |
| `security_label` | 28 | 9 | 0 | 67.9% |
| `stats` | 318 | 9 | 0 | 97.2% |
| `create_type` | 80 | 8 | 0 | 90.0% |
| `create_view` | 305 | 8 | 0 | 97.4% |
| `database` | 16 | 8 | 0 | 50.0% |
| `hash_index` | 96 | 8 | 0 | 91.7% |
| `numeric` | 1,018 | 8 | 0 | 99.2% |
| `numeric_big` | 552 | 8 | 0 | 98.6% |
| `create_cast` | 24 | 7 | 0 | 70.8% |
| `hash_part` | 28 | 7 | 0 | 75.0% |
| `rowsecurity` | 773 | 7 | 0 | 99.1% |
| `brin_bloom` | 38 | 6 | 0 | 84.2% |
| `create_function_sql` | 148 | 6 | 0 | 95.9% |
| `drop_operator` | 12 | 6 | 0 | 50.0% |
| `horology` | 330 | 6 | 0 | 98.2% |
| `multirangetypes` | 605 | 6 | 0 | 99.0% |
| `psql` | 164 | 6 | 0 | 96.3% |
| `timestamptz` | 361 | 6 | 0 | 98.3% |
| `aggregates` | 512 | 5 | 0 | 99.0% |
| `brin_multi` | 170 | 5 | 0 | 97.1% |
| `btree_index` | 92 | 5 | 0 | 94.6% |
| `fast_default` | 269 | 5 | 0 | 98.1% |
| `index_including` | 135 | 5 | 0 | 96.3% |
| `namespace` | 41 | 5 | 0 | 87.8% |
| `reloptions` | 62 | 5 | 0 | 91.9% |
| `tidrangescan` | 45 | 5 | 0 | 88.9% |
| `brin` | 66 | 4 | 0 | 93.9% |
| `collate` | 143 | 4 | 0 | 97.2% |
| `equivclass` | 79 | 4 | 0 | 94.9% |
| `errors` | 44 | 4 | 0 | 90.9% |
| `float4` | 100 | 4 | 0 | 96.0% |
| `float8` | 169 | 4 | 0 | 97.6% |
| `gist` | 62 | 4 | 0 | 93.5% |
| `largeobject` | 109 | 4 | 0 | 96.3% |
| `subselect` | 269 | 4 | 0 | 98.5% |
| `create_role` | 137 | 3 | 0 | 97.8% |
| `event_trigger_login` | 10 | 3 | 0 | 70.0% |
| `inherit` | 677 | 3 | 0 | 99.6% |
| `join` | 722 | 3 | 0 | 99.6% |
| `tidscan` | 49 | 3 | 0 | 93.9% |
| `truncate` | 193 | 3 | 0 | 98.4% |
| `expressions` | 71 | 2 | 0 | 97.2% |
| `generated` | 118 | 2 | 0 | 98.3% |
| `indirect_toast` | 27 | 2 | 0 | 92.6% |
| `limit` | 78 | 2 | 0 | 97.4% |
| `partition_join` | 600 | 2 | 0 | 99.7% |
| `plancache` | 97 | 2 | 0 | 97.9% |
| `prepare` | 33 | 2 | 0 | 93.9% |
| `spgist` | 31 | 2 | 0 | 93.5% |
| `tablesample` | 55 | 2 | 0 | 96.4% |
| `timetz` | 57 | 2 | 0 | 96.5% |
| `union` | 191 | 2 | 0 | 99.0% |
| `update` | 257 | 2 | 0 | 99.2% |
| `write_parallel` | 22 | 2 | 0 | 90.9% |
| `bit` | 132 | 1 | 0 | 99.2% |
| `encoding` | 59 | 1 | 0 | 98.3% |
| `gin` | 59 | 1 | 0 | 98.3% |
| `index_including_gist` | 50 | 1 | 0 | 98.0% |
| `memoize` | 69 | 1 | 0 | 98.6% |
| `misc` | 55 | 1 | 0 | 98.2% |
| `mvcc` | 9 | 1 | 0 | 88.9% |
| `name` | 40 | 1 | 0 | 97.5% |
| `numerology` | 62 | 1 | 0 | 98.4% |
| `oidjoins` | 1 | 1 | 0 | 0.0% |
| `psql_crosstab` | 8 | 1 | 0 | 87.5% |
| `rangetypes` | 407 | 1 | 0 | 99.8% |
| `replica_identity` | 56 | 1 | 0 | 98.2% |
| `roleattributes` | 80 | 1 | 0 | 98.8% |
| `select_parallel` | 235 | 1 | 0 | 99.6% |
| `select_views` | 52 | 1 | 0 | 98.1% |
| `tsrf` | 74 | 1 | 0 | 98.6% |
| `vacuum_parallel` | 14 | 1 | 0 | 92.9% |
| `xmlmap` | 40 | 1 | 0 | 97.5% |

</details>

## Known differences from PostgreSQL

Statements of the corpus that an engine accepts and PostgreSQL rejects. They are outside the full corpus, so no timing includes them. The bench stops on any other difference (`packages/pgtk-sql-bench/known-differences.tsv`).

| Statement | Engines | Why | Source |
|---|---|---|---|
| `corpus/numerology` #35 | pg_query::parse, pg_query::split_with_parser | libpg_query's scanner has no param_junk rule, so it accepts trailing junk after a parameter, which PostgreSQL rejects | `PREPARE p1 AS SELECT $1a;` |
| `corpus/numerology` #63 | pg_query::parse, pg_query::split_with_parser | libpg_query's scanner has no param_junk rule, so it accepts trailing junk after a parameter, which PostgreSQL rejects | `PREPARE p1 AS SELECT $0_1; -- -- Test implicit type conversions -- This fails for Postgres v6.1 (and earlier?) -- so let's try explicit conversions for now - tg…` |

## Per corpus file

The median time of one pass over each file. sqlparser's column covers its accepted subset of the file only.

<details>
<summary>222 corpus files</summary>

| Workload | Stmts | KiB | pgtk-sql | pgtk-sql (flat AST) | PostgreSQL 18.6 | pg_query.rs | pg_query.rs (raw parse) | sqlparser-rs | sqlparser coverage |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| `corpus/advisory_lock` | 22 | 2.2 | 0.153 ms | 0.144 ms | 0.084 ms | 0.315 ms | 0.056 ms | 0.327 ms | 100.0% |
| `corpus/aggregates` | 512 | 48.1 | 3.521 ms | 3.805 ms | 1.468 ms | 7.657 ms | 1.282 ms | 6.263 ms | 99.0% |
| `corpus/alter_generic` | 331 | 26.9 | 1.109 ms | 1.195 ms | 0.554 ms | 2.303 ms | 0.470 ms | 1.225 ms | 81.9% |
| `corpus/alter_operator` | 65 | 7.4 | 0.354 ms | 0.368 ms | 0.162 ms | 0.948 ms | 0.145 ms | 0.345 ms | 40.0% |
| `corpus/alter_table` | 1,651 | 110.3 | 5.716 ms | 5.836 ms | 2.748 ms | 11.429 ms | 2.341 ms | 7.883 ms | 93.4% |
| `corpus/amutils` | 10 | 4.1 | 0.197 ms | 0.210 ms | 0.080 ms | 0.464 ms | 0.074 ms | 0.408 ms | 100.0% |
| `corpus/arrays` | 483 | 29.4 | 2.189 ms | 2.272 ms | 0.980 ms | 5.263 ms | 0.848 ms | 3.652 ms | 90.1% |
| `corpus/async` | 11 | 0.7 | 0.023 ms | 0.024 ms | 0.015 ms | 0.055 ms | 0.013 ms | 0.048 ms | 100.0% |
| `corpus/bit` | 132 | 8.0 | 0.448 ms | 0.475 ms | 0.233 ms | 1.246 ms | 0.200 ms | 0.883 ms | 99.2% |
| `corpus/bitmapops` | 10 | 0.8 | 0.043 ms | 0.044 ms | 0.021 ms | 0.093 ms | 0.018 ms | 0.073 ms | 100.0% |
| `corpus/boolean` | 98 | 5.3 | 0.307 ms | 0.339 ms | 0.161 ms | 0.817 ms | 0.137 ms | 0.547 ms | 100.0% |
| `corpus/box` | 101 | 7.7 | 0.455 ms | 0.500 ms | 0.207 ms | 1.191 ms | 0.181 ms | 0.863 ms | 100.0% |
| `corpus/brin` | 66 | 10.9 | 0.485 ms | 0.521 ms | 0.231 ms | 1.242 ms | 0.207 ms | 0.920 ms | 93.9% |
| `corpus/brin_bloom` | 38 | 8.9 | 0.316 ms | 0.346 ms | 0.153 ms | 0.889 ms | 0.138 ms | 0.622 ms | 84.2% |
| `corpus/brin_multi` | 170 | 19.5 | 0.834 ms | 0.933 ms | 0.401 ms | 2.219 ms | 0.351 ms | 1.626 ms | 97.1% |
| `corpus/btree_index` | 92 | 8.9 | 0.390 ms | 0.422 ms | 0.187 ms | 0.902 ms | 0.162 ms | 0.668 ms | 94.6% |
| `corpus/case` | 64 | 6.1 | 0.350 ms | 0.341 ms | 0.150 ms | 0.765 ms | 0.131 ms | 0.602 ms | 100.0% |
| `corpus/char` | 32 | 1.7 | 0.099 ms | 0.105 ms | 0.050 ms | 0.243 ms | 0.043 ms | 0.164 ms | 100.0% |
| `corpus/circle` | 22 | 1.2 | 0.077 ms | 0.087 ms | 0.038 ms | 0.175 ms | 0.032 ms | 0.142 ms | 100.0% |
| `corpus/cluster` | 204 | 12.1 | 0.763 ms | 0.812 ms | 0.350 ms | 1.681 ms | 0.302 ms | 1.201 ms | 88.2% |
| `corpus/collate` | 143 | 10.6 | 0.696 ms | 0.731 ms | 0.307 ms | 1.605 ms | 0.266 ms | 1.176 ms | 97.2% |
| `corpus/combocid` | 62 | 2.6 | 0.155 ms | 0.165 ms | 0.085 ms | 0.379 ms | 0.071 ms | 0.268 ms | 100.0% |
| `corpus/comments` | 6 | 1.0 | 0.015 ms | 0.016 ms | 0.012 ms | 0.030 ms | 0.010 ms | 0.029 ms | 100.0% |
| `corpus/compression` | 87 | 4.9 | 0.321 ms | 0.329 ms | 0.147 ms | 0.626 ms | 0.124 ms | 0.425 ms | 77.0% |
| `corpus/constraints` | 315 | 18.0 | 1.025 ms | 1.050 ms | 0.498 ms | 2.145 ms | 0.426 ms | 1.549 ms | 93.0% |
| `corpus/conversion` | 63 | 12.6 | 0.461 ms | 0.499 ms | 0.214 ms | 1.100 ms | 0.192 ms | 0.538 ms | 38.1% |
| `corpus/copy` | 77 | 6.7 | 0.314 ms | 0.313 ms | 0.148 ms | 0.603 ms | 0.129 ms | 0.381 ms | 81.8% |
| `corpus/copy2` | 198 | 8.7 | 0.506 ms | 0.526 ms | 0.262 ms | 1.019 ms | 0.218 ms | 0.558 ms | 86.4% |
| `corpus/copydml` | 59 | 3.6 | 0.186 ms | 0.195 ms | 0.088 ms | 0.338 ms | 0.076 ms | 0.279 ms | 100.0% |
| `corpus/copyselect` | 31 | 1.6 | 0.111 ms | 0.115 ms | 0.050 ms | 0.239 ms | 0.043 ms | 0.173 ms | 100.0% |
| `corpus/create_aggregate` | 59 | 8.0 | 0.385 ms | 0.414 ms | 0.163 ms | 0.829 ms | 0.149 ms | 0.320 ms | 71.2% |
| `corpus/create_am` | 138 | 13.7 | 0.698 ms | 0.725 ms | 0.310 ms | 1.472 ms | 0.274 ms | 0.920 ms | 70.3% |
| `corpus/create_cast` | 24 | 2.2 | 0.117 ms | 0.117 ms | 0.053 ms | 0.250 ms | 0.047 ms | 0.130 ms | 70.8% |
| `corpus/create_function_c` | 2 | 0.3 | 0.010 ms | 0.010 ms | 0.005 ms | 0.024 ms | 0.005 ms | 0.012 ms | 100.0% |
| `corpus/create_function_sql` | 148 | 12.1 | 0.638 ms | 0.651 ms | 0.292 ms | 1.552 ms | 0.252 ms | 0.929 ms | 95.9% |
| `corpus/create_index` | 606 | 46.3 | 2.327 ms | 2.472 ms | 1.125 ms | 5.400 ms | 0.972 ms | 3.853 ms | 86.0% |
| `corpus/create_index_spgist` | 202 | 16.3 | 0.878 ms | 0.993 ms | 0.404 ms | 2.323 ms | 0.352 ms | 1.802 ms | 100.0% |
| `corpus/create_misc` | 88 | 5.6 | 0.368 ms | 0.413 ms | 0.163 ms | 0.798 ms | 0.140 ms | 0.542 ms | 89.8% |
| `corpus/create_operator` | 88 | 6.4 | 0.294 ms | 0.296 ms | 0.145 ms | 0.610 ms | 0.125 ms | 0.210 ms | 71.6% |
| `corpus/create_procedure` | 107 | 5.3 | 0.340 ms | 0.333 ms | 0.164 ms | 0.771 ms | 0.140 ms | 0.301 ms | 73.8% |
| `corpus/create_role` | 137 | 8.5 | 0.273 ms | 0.281 ms | 0.173 ms | 0.540 ms | 0.145 ms | 0.337 ms | 97.8% |
| `corpus/create_schema` | 27 | 2.8 | 0.094 ms | 0.098 ms | 0.049 ms | 0.145 ms | 0.042 ms | 0.017 ms | 33.3% |
| `corpus/create_table` | 323 | 27.6 | 1.323 ms | 1.331 ms | 0.621 ms | 2.444 ms | 0.532 ms | 2.155 ms | 96.0% |
| `corpus/create_table_like` | 144 | 8.5 | 0.525 ms | 0.540 ms | 0.245 ms | 1.054 ms | 0.208 ms | 0.587 ms | 75.0% |
| `corpus/create_type` | 80 | 7.3 | 0.351 ms | 0.349 ms | 0.162 ms | 0.755 ms | 0.143 ms | 0.425 ms | 90.0% |
| `corpus/create_view` | 305 | 24.5 | 1.626 ms | 1.720 ms | 0.714 ms | 3.747 ms | 0.625 ms | 2.522 ms | 97.4% |
| `corpus/database` | 16 | 0.9 | 0.049 ms | 0.048 ms | 0.026 ms | 0.082 ms | 0.021 ms | 0.033 ms | 50.0% |
| `corpus/date` | 270 | 11.3 | 0.559 ms | 0.634 ms | 0.347 ms | 1.802 ms | 0.290 ms | 1.092 ms | 100.0% |
| `corpus/dbsize` | 25 | 3.0 | 0.139 ms | 0.155 ms | 0.069 ms | 0.427 ms | 0.062 ms | 0.288 ms | 100.0% |
| `corpus/delete` | 10 | 0.6 | 0.049 ms | 0.049 ms | 0.021 ms | 0.096 ms | 0.018 ms | 0.077 ms | 100.0% |
| `corpus/dependency` | 62 | 3.3 | 0.179 ms | 0.175 ms | 0.090 ms | 0.308 ms | 0.076 ms | 0.179 ms | 82.3% |
| `corpus/domain` | 461 | 24.6 | 1.583 ms | 1.600 ms | 0.737 ms | 3.340 ms | 0.624 ms | 1.822 ms | 76.8% |
| `corpus/drop_if_exists` | 161 | 8.4 | 0.384 ms | 0.392 ms | 0.209 ms | 0.796 ms | 0.177 ms | 0.297 ms | 67.7% |
| `corpus/drop_operator` | 12 | 1.3 | 0.080 ms | 0.084 ms | 0.032 ms | 0.197 ms | 0.029 ms | 0.091 ms | 50.0% |
| `corpus/encoding` | 59 | 7.8 | 0.292 ms | 0.292 ms | 0.148 ms | 0.711 ms | 0.130 ms | 0.643 ms | 98.3% |
| `corpus/enum` | 170 | 9.2 | 0.493 ms | 0.513 ms | 0.251 ms | 1.067 ms | 0.211 ms | 0.773 ms | 100.0% |
| `corpus/equivclass` | 79 | 8.0 | 0.478 ms | 0.516 ms | 0.200 ms | 1.161 ms | 0.180 ms | 0.786 ms | 94.9% |
| `corpus/errors` | 44 | 2.7 | 0.128 ms | 0.129 ms | 0.067 ms | 0.272 ms | 0.058 ms | 0.166 ms | 90.9% |
| `corpus/euc_kr` | 1 | 0.1 | 0.009 ms | 0.008 ms | 0.004 ms | 0.016 ms | 0.003 ms | 0.016 ms | 100.0% |
| `corpus/event_trigger` | 229 | 21.1 | 0.807 ms | 0.797 ms | 0.398 ms | 1.413 ms | 0.346 ms | 0.728 ms | 62.4% |
| `corpus/event_trigger_login` | 10 | 0.6 | 0.034 ms | 0.032 ms | 0.015 ms | 0.056 ms | 0.013 ms | 0.035 ms | 70.0% |
| `corpus/explain` | 50 | 5.2 | 0.143 ms | 0.147 ms | 0.086 ms | 0.326 ms | 0.075 ms | 0.275 ms | 100.0% |
| `corpus/expressions` | 71 | 6.1 | 0.380 ms | 0.381 ms | 0.168 ms | 0.922 ms | 0.149 ms | 0.637 ms | 97.2% |
| `corpus/fast_default` | 269 | 17.3 | 1.095 ms | 1.098 ms | 0.491 ms | 2.357 ms | 0.425 ms | 1.686 ms | 98.1% |
| `corpus/float4` | 100 | 11.2 | 0.476 ms | 0.498 ms | 0.218 ms | 1.260 ms | 0.191 ms | 0.897 ms | 96.0% |
| `corpus/float8` | 169 | 15.9 | 0.756 ms | 0.836 ms | 0.358 ms | 2.065 ms | 0.312 ms | 1.479 ms | 97.6% |
| `corpus/foreign_data` | 526 | 32.2 | 1.586 ms | 1.634 ms | 0.774 ms | 2.805 ms | 0.657 ms | 1.656 ms | 71.5% |
| `corpus/foreign_key` | 1,151 | 79.3 | 3.982 ms | 4.175 ms | 1.932 ms | 8.352 ms | 1.652 ms | 6.051 ms | 96.9% |
| `corpus/functional_deps` | 40 | 5.1 | 0.321 ms | 0.340 ms | 0.131 ms | 0.742 ms | 0.120 ms | 0.574 ms | 100.0% |
| `corpus/generated` | 118 | 7.3 | 0.498 ms | 0.498 ms | 0.222 ms | 1.107 ms | 0.191 ms | 0.800 ms | 98.3% |
| `corpus/geometry` | 162 | 14.2 | 0.995 ms | 1.179 ms | 0.419 ms | 2.547 ms | 0.383 ms | 1.924 ms | 100.0% |
| `corpus/gin` | 59 | 5.3 | 0.306 ms | 0.308 ms | 0.135 ms | 0.685 ms | 0.119 ms | 0.521 ms | 98.3% |
| `corpus/gist` | 62 | 6.1 | 0.402 ms | 0.434 ms | 0.169 ms | 0.943 ms | 0.152 ms | 0.839 ms | 93.5% |
| `corpus/groupingsets` | 171 | 20.1 | 1.609 ms | 1.789 ms | 0.631 ms | 3.907 ms | 0.580 ms | 2.930 ms | 93.6% |
| `corpus/guc` | 214 | 9.5 | 0.448 ms | 0.473 ms | 0.264 ms | 0.975 ms | 0.223 ms | 0.728 ms | 100.0% |
| `corpus/hash_func` | 41 | 12.0 | 0.676 ms | 0.782 ms | 0.282 ms | 2.033 ms | 0.264 ms | 1.373 ms | 100.0% |
| `corpus/hash_index` | 96 | 7.7 | 0.365 ms | 0.373 ms | 0.173 ms | 0.756 ms | 0.149 ms | 0.561 ms | 91.7% |
| `corpus/hash_part` | 28 | 2.8 | 0.137 ms | 0.143 ms | 0.066 ms | 0.307 ms | 0.058 ms | 0.188 ms | 75.0% |
| `corpus/horology` | 330 | 23.5 | 0.960 ms | 1.039 ms | 0.555 ms | 2.772 ms | 0.482 ms | 1.804 ms | 98.2% |
| `corpus/identity` | 270 | 19.0 | 1.037 ms | 1.053 ms | 0.469 ms | 2.009 ms | 0.400 ms | 1.403 ms | 89.6% |
| `corpus/incremental_sort` | 119 | 12.4 | 0.637 ms | 0.688 ms | 0.278 ms | 1.565 ms | 0.248 ms | 1.162 ms | 100.0% |
| `corpus/index_including` | 135 | 10.1 | 0.704 ms | 0.753 ms | 0.300 ms | 1.696 ms | 0.262 ms | 1.208 ms | 96.3% |
| `corpus/index_including_gist` | 50 | 3.6 | 0.288 ms | 0.321 ms | 0.122 ms | 0.778 ms | 0.107 ms | 0.570 ms | 98.0% |
| `corpus/indexing` | 560 | 43.6 | 2.262 ms | 2.390 ms | 1.048 ms | 4.877 ms | 0.905 ms | 3.792 ms | 92.1% |
| `corpus/indirect_toast` | 27 | 2.7 | 0.150 ms | 0.152 ms | 0.069 ms | 0.346 ms | 0.061 ms | 0.249 ms | 92.6% |
| `corpus/inet` | 109 | 6.8 | 0.433 ms | 0.484 ms | 0.204 ms | 1.163 ms | 0.176 ms | 0.798 ms | 100.0% |
| `corpus/infinite_recurse` | 2 | 0.6 | 0.011 ms | 0.010 ms | 0.006 ms | 0.018 ms | 0.005 ms | 0.014 ms | 100.0% |
| `corpus/inherit` | 677 | 46.3 | 2.935 ms | 3.087 ms | 1.296 ms | 6.623 ms | 1.119 ms | 5.020 ms | 99.6% |
| `corpus/init_privs` | 4 | 0.3 | 0.017 ms | 0.016 ms | 0.007 ms | 0.030 ms | 0.006 ms | 0.023 ms | 100.0% |
| `corpus/insert` | 387 | 27.4 | 1.568 ms | 1.622 ms | 0.702 ms | 3.126 ms | 0.604 ms | 2.214 ms | 91.5% |
| `corpus/insert_conflict` | 257 | 27.8 | 1.258 ms | 1.350 ms | 0.574 ms | 2.575 ms | 0.499 ms | 1.779 ms | 89.5% |
| `corpus/int2` | 76 | 3.6 | 0.264 ms | 0.294 ms | 0.129 ms | 0.749 ms | 0.110 ms | 0.451 ms | 100.0% |
| `corpus/int4` | 94 | 5.2 | 0.375 ms | 0.419 ms | 0.174 ms | 1.075 ms | 0.151 ms | 0.678 ms | 100.0% |
| `corpus/int8` | 167 | 10.0 | 0.602 ms | 0.675 ms | 0.297 ms | 1.747 ms | 0.257 ms | 1.159 ms | 100.0% |
| `corpus/interval` | 442 | 29.8 | 1.159 ms | 1.266 ms | 0.708 ms | 3.685 ms | 0.600 ms | 2.394 ms | 100.0% |
| `corpus/join` | 722 | 84.3 | 5.937 ms | 6.518 ms | 2.286 ms | 13.785 ms | 2.065 ms | 10.928 ms | 99.6% |
| `corpus/join_hash` | 279 | 22.0 | 1.014 ms | 1.116 ms | 0.485 ms | 2.296 ms | 0.426 ms | 1.830 ms | 100.0% |
| `corpus/json` | 406 | 29.1 | 1.458 ms | 1.558 ms | 0.765 ms | 4.196 ms | 0.659 ms | 2.879 ms | 95.1% |
| `corpus/json_encoding` | 43 | 3.2 | 0.098 ms | 0.105 ms | 0.066 ms | 0.309 ms | 0.056 ms | 0.178 ms | 100.0% |
| `corpus/jsonb` | 855 | 54.3 | 2.731 ms | 2.955 ms | 1.437 ms | 7.463 ms | 1.224 ms | 5.066 ms | 93.2% |
| `corpus/jsonb_jsonpath` | 766 | 58.2 | 1.755 ms | 2.016 ms | 1.160 ms | 5.308 ms | 0.977 ms | 4.639 ms | 100.0% |
| `corpus/jsonpath` | 224 | 8.1 | 0.369 ms | 0.426 ms | 0.259 ms | 1.161 ms | 0.205 ms | 0.730 ms | 100.0% |
| `corpus/jsonpath_encoding` | 31 | 2.1 | 0.060 ms | 0.068 ms | 0.042 ms | 0.166 ms | 0.035 ms | 0.117 ms | 100.0% |
| `corpus/largeobject` | 109 | 6.7 | 0.293 ms | 0.305 ms | 0.157 ms | 0.688 ms | 0.131 ms | 0.569 ms | 96.3% |
| `corpus/limit` | 78 | 5.5 | 0.354 ms | 0.383 ms | 0.158 ms | 0.791 ms | 0.140 ms | 0.607 ms | 97.4% |
| `corpus/line` | 35 | 1.8 | 0.093 ms | 0.101 ms | 0.051 ms | 0.233 ms | 0.043 ms | 0.175 ms | 100.0% |
| `corpus/lock` | 130 | 6.0 | 0.291 ms | 0.302 ms | 0.163 ms | 0.632 ms | 0.136 ms | 0.425 ms | 100.0% |
| `corpus/lseg` | 16 | 0.8 | 0.044 ms | 0.046 ms | 0.023 ms | 0.098 ms | 0.019 ms | 0.083 ms | 100.0% |
| `corpus/macaddr` | 30 | 1.8 | 0.093 ms | 0.098 ms | 0.047 ms | 0.229 ms | 0.040 ms | 0.173 ms | 100.0% |
| `corpus/macaddr8` | 63 | 3.8 | 0.159 ms | 0.175 ms | 0.090 ms | 0.449 ms | 0.076 ms | 0.315 ms | 100.0% |
| `corpus/maintain_every` | 16 | 0.9 | 0.043 ms | 0.042 ms | 0.023 ms | 0.080 ms | 0.019 ms | 0.061 ms | 100.0% |
| `corpus/matview` | 179 | 12.2 | 0.669 ms | 0.683 ms | 0.320 ms | 1.341 ms | 0.266 ms | 0.845 ms | 89.4% |
| `corpus/md5` | 14 | 1.3 | 0.047 ms | 0.053 ms | 0.025 ms | 0.127 ms | 0.021 ms | 0.095 ms | 100.0% |
| `corpus/memoize` | 69 | 6.7 | 0.309 ms | 0.312 ms | 0.142 ms | 0.646 ms | 0.125 ms | 0.531 ms | 98.6% |
| `corpus/merge` | 563 | 48.2 | 2.672 ms | 2.747 ms | 1.159 ms | 5.742 ms | 1.011 ms | 4.068 ms | 96.8% |
| `corpus/misc` | 55 | 5.9 | 0.293 ms | 0.320 ms | 0.133 ms | 0.668 ms | 0.118 ms | 0.514 ms | 98.2% |
| `corpus/misc_functions` | 112 | 8.2 | 0.457 ms | 0.472 ms | 0.214 ms | 1.076 ms | 0.184 ms | 0.755 ms | 89.3% |
| `corpus/misc_sanity` | 5 | 1.8 | 0.068 ms | 0.070 ms | 0.029 ms | 0.182 ms | 0.027 ms | 0.127 ms | 100.0% |
| `corpus/money` | 109 | 4.2 | 0.265 ms | 0.283 ms | 0.148 ms | 0.772 ms | 0.123 ms | 0.497 ms | 100.0% |
| `corpus/multirangetypes` | 605 | 40.8 | 2.457 ms | 2.757 ms | 1.194 ms | 6.518 ms | 1.032 ms | 5.319 ms | 99.0% |
| `corpus/mvcc` | 9 | 1.2 | 0.030 ms | 0.027 ms | 0.016 ms | 0.050 ms | 0.014 ms | 0.037 ms | 88.9% |
| `corpus/name` | 40 | 3.1 | 0.135 ms | 0.147 ms | 0.071 ms | 0.337 ms | 0.062 ms | 0.257 ms | 97.5% |
| `corpus/namespace` | 41 | 2.7 | 0.149 ms | 0.145 ms | 0.070 ms | 0.272 ms | 0.061 ms | 0.166 ms | 87.8% |
| `corpus/numeric` | 1,018 | 59.8 | 3.138 ms | 3.442 ms | 1.623 ms | 8.321 ms | 1.370 ms | 6.274 ms | 99.2% |
| `corpus/numeric_big` | 552 | 297.2 | 2.063 ms | 2.227 ms | 1.668 ms | 6.014 ms | 1.528 ms | 5.266 ms | 98.6% |
| `corpus/numerology` | 62 | 3.0 | 0.185 ms | 0.198 ms | 0.104 ms | 0.446 ms | 0.087 ms | 0.361 ms | 98.4% |
| `corpus/object_address` | 81 | 13.0 | 0.513 ms | 0.501 ms | 0.236 ms | 1.090 ms | 0.209 ms | 0.631 ms | 82.7% |
| `corpus/oid` | 37 | 1.7 | 0.109 ms | 0.121 ms | 0.055 ms | 0.275 ms | 0.046 ms | 0.202 ms | 100.0% |
| `corpus/oidjoins` | 1 | 1.5 | 0.003 ms | 0.003 ms | 0.006 ms | 0.010 ms | 0.005 ms |  | 0.0% |
| `corpus/opr_sanity` | 130 | 52.1 | 2.071 ms | 2.392 ms | 0.908 ms | 6.315 ms | 0.858 ms | 4.598 ms | 100.0% |
| `corpus/partition_aggregate` | 135 | 16.7 | 1.019 ms | 1.121 ms | 0.430 ms | 2.598 ms | 0.381 ms | 2.060 ms | 100.0% |
| `corpus/partition_info` | 73 | 5.3 | 0.257 ms | 0.269 ms | 0.129 ms | 0.648 ms | 0.110 ms | 0.443 ms | 87.7% |
| `corpus/partition_join` | 600 | 64.2 | 4.668 ms | 5.311 ms | 1.861 ms | 12.580 ms | 1.675 ms | 9.398 ms | 99.7% |
| `corpus/partition_prune` | 697 | 55.4 | 3.191 ms | 3.350 ms | 1.418 ms | 7.437 ms | 1.230 ms | 5.826 ms | 98.4% |
| `corpus/password` | 45 | 3.5 | 0.110 ms | 0.113 ms | 0.067 ms | 0.240 ms | 0.057 ms | 0.183 ms | 100.0% |
| `corpus/path` | 23 | 1.2 | 0.063 ms | 0.069 ms | 0.034 ms | 0.146 ms | 0.028 ms | 0.116 ms | 100.0% |
| `corpus/pg_lsn` | 31 | 1.8 | 0.116 ms | 0.122 ms | 0.058 ms | 0.335 ms | 0.050 ms | 0.207 ms | 100.0% |
| `corpus/plancache` | 97 | 5.5 | 0.293 ms | 0.292 ms | 0.145 ms | 0.580 ms | 0.121 ms | 0.438 ms | 97.9% |
| `corpus/plpgsql` | 941 | 117.9 | 3.214 ms | 3.362 ms | 1.736 ms | 7.423 ms | 1.504 ms | 4.856 ms | 93.9% |
| `corpus/point` | 43 | 3.1 | 0.208 ms | 0.221 ms | 0.091 ms | 0.483 ms | 0.080 ms | 0.350 ms | 100.0% |
| `corpus/polygon` | 62 | 5.3 | 0.265 ms | 0.292 ms | 0.125 ms | 0.697 ms | 0.109 ms | 0.504 ms | 100.0% |
| `corpus/polymorphism` | 423 | 36.8 | 1.989 ms | 2.155 ms | 0.900 ms | 4.990 ms | 0.790 ms | 3.177 ms | 95.7% |
| `corpus/portals` | 349 | 13.6 | 0.793 ms | 0.831 ms | 0.426 ms | 1.584 ms | 0.345 ms | 1.011 ms | 87.1% |
| `corpus/portals_p2` | 41 | 1.2 | 0.066 ms | 0.075 ms | 0.042 ms | 0.164 ms | 0.033 ms | 0.114 ms | 100.0% |
| `corpus/predicate` | 42 | 5.3 | 0.235 ms | 0.252 ms | 0.099 ms | 0.533 ms | 0.088 ms | 0.405 ms | 100.0% |
| `corpus/prepare` | 33 | 2.2 | 0.136 ms | 0.134 ms | 0.064 ms | 0.316 ms | 0.055 ms | 0.208 ms | 93.9% |
| `corpus/prepared_xacts` | 83 | 3.8 | 0.174 ms | 0.182 ms | 0.104 ms | 0.428 ms | 0.086 ms | 0.270 ms | 81.9% |
| `corpus/privileges` | 1,216 | 70.3 | 3.708 ms | 3.840 ms | 1.826 ms | 7.825 ms | 1.539 ms | 5.508 ms | 92.4% |
| `corpus/psql` | 164 | 4.0 | 0.263 ms | 0.284 ms | 0.163 ms | 0.546 ms | 0.130 ms | 0.352 ms | 96.3% |
| `corpus/psql_crosstab` | 8 | 0.8 | 0.059 ms | 0.056 ms | 0.025 ms | 0.122 ms | 0.022 ms | 0.053 ms | 87.5% |
| `corpus/publication` | 646 | 45.8 | 1.763 ms | 1.825 ms | 0.954 ms | 3.285 ms | 0.811 ms | 1.418 ms | 56.8% |
| `corpus/random` | 48 | 9.0 | 0.356 ms | 0.374 ms | 0.153 ms | 0.832 ms | 0.137 ms | 0.703 ms | 100.0% |
| `corpus/rangefuncs` | 428 | 32.6 | 2.124 ms | 2.201 ms | 0.903 ms | 5.074 ms | 0.789 ms | 2.935 ms | 93.5% |
| `corpus/rangetypes` | 407 | 26.9 | 1.645 ms | 1.808 ms | 0.782 ms | 4.085 ms | 0.676 ms | 3.319 ms | 99.8% |
| `corpus/regex` | 105 | 5.7 | 0.235 ms | 0.258 ms | 0.154 ms | 0.723 ms | 0.128 ms | 0.552 ms | 100.0% |
| `corpus/regproc` | 105 | 4.7 | 0.221 ms | 0.254 ms | 0.140 ms | 0.658 ms | 0.115 ms | 0.522 ms | 100.0% |
| `corpus/reindex_catalog` | 20 | 1.4 | 0.026 ms | 0.027 ms | 0.022 ms | 0.049 ms | 0.018 ms | 0.007 ms | 15.0% |
| `corpus/reloptions` | 62 | 5.3 | 0.251 ms | 0.264 ms | 0.121 ms | 0.548 ms | 0.104 ms | 0.404 ms | 91.9% |
| `corpus/replica_identity` | 56 | 5.3 | 0.186 ms | 0.193 ms | 0.097 ms | 0.391 ms | 0.084 ms | 0.305 ms | 98.2% |
| `corpus/returning` | 77 | 4.5 | 0.380 ms | 0.378 ms | 0.154 ms | 0.821 ms | 0.134 ms | 0.579 ms | 100.0% |
| `corpus/roleattributes` | 80 | 8.8 | 0.290 ms | 0.339 ms | 0.171 ms | 1.062 ms | 0.153 ms | 0.659 ms | 98.8% |
| `corpus/rowsecurity` | 773 | 55.9 | 2.849 ms | 3.026 ms | 1.337 ms | 6.355 ms | 1.154 ms | 4.822 ms | 99.1% |
| `corpus/rowtypes` | 237 | 17.8 | 1.258 ms | 1.298 ms | 0.542 ms | 2.882 ms | 0.470 ms | 2.149 ms | 86.5% |
| `corpus/rules` | 618 | 42.0 | 2.386 ms | 2.520 ms | 1.116 ms | 5.228 ms | 0.956 ms | 3.945 ms | 97.7% |
| `corpus/sanity_check` | 3 | 0.8 | 0.043 ms | 0.043 ms | 0.018 ms | 0.111 ms | 0.017 ms | 0.084 ms | 100.0% |
| `corpus/security_label` | 28 | 1.4 | 0.074 ms | 0.071 ms | 0.037 ms | 0.124 ms | 0.031 ms | 0.057 ms | 67.9% |
| `corpus/select` | 87 | 7.7 | 0.431 ms | 0.446 ms | 0.189 ms | 1.029 ms | 0.167 ms | 0.775 ms | 100.0% |
| `corpus/select_distinct` | 76 | 5.5 | 0.265 ms | 0.278 ms | 0.131 ms | 0.629 ms | 0.114 ms | 0.498 ms | 100.0% |
| `corpus/select_distinct_on` | 8 | 1.3 | 0.059 ms | 0.063 ms | 0.026 ms | 0.150 ms | 0.024 ms | 0.115 ms | 100.0% |
| `corpus/select_having` | 23 | 1.6 | 0.113 ms | 0.122 ms | 0.051 ms | 0.280 ms | 0.044 ms | 0.215 ms | 100.0% |
| `corpus/select_implicit` | 44 | 5.1 | 0.226 ms | 0.247 ms | 0.104 ms | 0.574 ms | 0.091 ms | 0.469 ms | 100.0% |
| `corpus/select_into` | 67 | 4.7 | 0.265 ms | 0.275 ms | 0.121 ms | 0.514 ms | 0.104 ms | 0.268 ms | 74.6% |
| `corpus/select_parallel` | 235 | 17.0 | 1.054 ms | 1.098 ms | 0.453 ms | 2.223 ms | 0.392 ms | 1.719 ms | 99.6% |
| `corpus/select_views` | 52 | 5.1 | 0.242 ms | 0.251 ms | 0.108 ms | 0.541 ms | 0.095 ms | 0.408 ms | 98.1% |
| `corpus/sequence` | 260 | 11.5 | 0.611 ms | 0.646 ms | 0.336 ms | 1.382 ms | 0.279 ms | 0.887 ms | 86.5% |
| `corpus/spgist` | 31 | 3.4 | 0.209 ms | 0.210 ms | 0.086 ms | 0.444 ms | 0.076 ms | 0.348 ms | 93.5% |
| `corpus/sqljson` | 214 | 17.6 | 1.131 ms | 1.144 ms | 0.509 ms | 2.563 ms | 0.449 ms | 1.166 ms | 57.9% |
| `corpus/sqljson_jsontable` | 113 | 17.2 | 0.899 ms | 0.933 ms | 0.391 ms | 2.008 ms | 0.354 ms | 0.349 ms | 46.0% |
| `corpus/sqljson_queryfuncs` | 299 | 24.7 | 1.244 ms | 1.247 ms | 0.633 ms | 3.005 ms | 0.553 ms | 0.794 ms | 39.1% |
| `corpus/stats` | 318 | 19.1 | 0.837 ms | 0.860 ms | 0.451 ms | 1.846 ms | 0.379 ms | 1.372 ms | 97.2% |
| `corpus/stats_ext` | 811 | 76.8 | 2.853 ms | 2.932 ms | 1.458 ms | 7.651 ms | 1.252 ms | 4.149 ms | 82.2% |
| `corpus/strings` | 437 | 28.1 | 1.421 ms | 1.541 ms | 0.759 ms | 3.657 ms | 0.649 ms | 2.914 ms | 94.5% |
| `corpus/subscription` | 155 | 12.5 | 0.383 ms | 0.409 ms | 0.216 ms | 0.689 ms | 0.184 ms | 0.147 ms | 33.5% |
| `corpus/subselect` | 269 | 30.2 | 2.042 ms | 2.189 ms | 0.804 ms | 4.496 ms | 0.722 ms | 3.639 ms | 98.5% |
| `corpus/sysviews` | 27 | 3.4 | 0.132 ms | 0.142 ms | 0.064 ms | 0.303 ms | 0.057 ms | 0.244 ms | 100.0% |
| `corpus/tablesample` | 55 | 3.9 | 0.243 ms | 0.254 ms | 0.105 ms | 0.502 ms | 0.091 ms | 0.387 ms | 96.4% |
| `corpus/tablespace` | 200 | 17.0 | 0.760 ms | 0.804 ms | 0.365 ms | 1.420 ms | 0.316 ms | 0.911 ms | 64.0% |
| `corpus/temp` | 161 | 7.8 | 0.383 ms | 0.385 ms | 0.208 ms | 0.776 ms | 0.171 ms | 0.566 ms | 91.3% |
| `corpus/test_setup` | 60 | 5.0 | 0.273 ms | 0.278 ms | 0.125 ms | 0.546 ms | 0.109 ms | 0.310 ms | 76.7% |
| `corpus/text` | 73 | 3.9 | 0.245 ms | 0.261 ms | 0.129 ms | 0.619 ms | 0.110 ms | 0.450 ms | 80.8% |
| `corpus/tid` | 41 | 2.1 | 0.128 ms | 0.134 ms | 0.067 ms | 0.293 ms | 0.056 ms | 0.219 ms | 100.0% |
| `corpus/tidrangescan` | 45 | 3.1 | 0.194 ms | 0.204 ms | 0.088 ms | 0.495 ms | 0.077 ms | 0.344 ms | 88.9% |
| `corpus/tidscan` | 49 | 3.5 | 0.241 ms | 0.252 ms | 0.100 ms | 0.583 ms | 0.087 ms | 0.365 ms | 93.9% |
| `corpus/time` | 44 | 2.9 | 0.114 ms | 0.122 ms | 0.068 ms | 0.330 ms | 0.058 ms | 0.226 ms | 100.0% |
| `corpus/timestamp` | 169 | 15.4 | 0.593 ms | 0.661 ms | 0.320 ms | 1.624 ms | 0.279 ms | 1.208 ms | 100.0% |
| `corpus/timestamptz` | 361 | 26.9 | 1.003 ms | 1.109 ms | 0.578 ms | 2.830 ms | 0.488 ms | 2.021 ms | 98.3% |
| `corpus/timetz` | 57 | 4.3 | 0.160 ms | 0.176 ms | 0.092 ms | 0.451 ms | 0.078 ms | 0.294 ms | 96.5% |
| `corpus/transactions` | 433 | 15.6 | 0.722 ms | 0.754 ms | 0.460 ms | 1.642 ms | 0.374 ms | 1.057 ms | 96.1% |
| `corpus/triggers` | 1,043 | 94.9 | 4.040 ms | 4.146 ms | 1.902 ms | 7.713 ms | 1.645 ms | 5.809 ms | 94.2% |
| `corpus/truncate` | 193 | 9.3 | 0.511 ms | 0.521 ms | 0.262 ms | 1.067 ms | 0.218 ms | 0.755 ms | 98.4% |
| `corpus/tsdicts` | 126 | 9.6 | 0.349 ms | 0.394 ms | 0.202 ms | 0.867 ms | 0.172 ms | 0.675 ms | 88.1% |
| `corpus/tsearch` | 408 | 33.9 | 1.355 ms | 1.517 ms | 0.733 ms | 3.648 ms | 0.628 ms | 2.925 ms | 96.6% |
| `corpus/tsrf` | 74 | 7.6 | 0.530 ms | 0.563 ms | 0.217 ms | 1.186 ms | 0.194 ms | 1.023 ms | 98.6% |
| `corpus/tstypes` | 223 | 12.8 | 0.626 ms | 0.702 ms | 0.351 ms | 1.745 ms | 0.304 ms | 1.257 ms | 100.0% |
| `corpus/tuplesort` | 103 | 9.8 | 0.414 ms | 0.444 ms | 0.206 ms | 0.972 ms | 0.182 ms | 0.788 ms | 84.5% |
| `corpus/txid` | 34 | 2.3 | 0.096 ms | 0.100 ms | 0.054 ms | 0.231 ms | 0.046 ms | 0.175 ms | 100.0% |
| `corpus/type_sanity` | 60 | 17.1 | 0.845 ms | 0.965 ms | 0.349 ms | 2.436 ms | 0.327 ms | 1.792 ms | 100.0% |
| `corpus/typed_table` | 28 | 1.6 | 0.127 ms | 0.115 ms | 0.055 ms | 0.208 ms | 0.047 ms | 0.084 ms | 60.7% |
| `corpus/unicode` | 16 | 1.2 | 0.077 ms | 0.082 ms | 0.037 ms | 0.187 ms | 0.032 ms | 0.138 ms | 100.0% |
| `corpus/union` | 191 | 17.6 | 1.226 ms | 1.324 ms | 0.503 ms | 2.776 ms | 0.457 ms | 2.435 ms | 99.0% |
| `corpus/updatable_views` | 1,100 | 74.5 | 4.768 ms | 5.047 ms | 2.061 ms | 10.500 ms | 1.765 ms | 7.727 ms | 97.9% |
| `corpus/update` | 257 | 24.2 | 1.224 ms | 1.259 ms | 0.547 ms | 2.835 ms | 0.479 ms | 1.899 ms | 99.2% |
| `corpus/uuid` | 44 | 3.7 | 0.166 ms | 0.177 ms | 0.081 ms | 0.355 ms | 0.069 ms | 0.290 ms | 100.0% |
| `corpus/vacuum` | 291 | 14.1 | 0.769 ms | 0.799 ms | 0.404 ms | 1.647 ms | 0.336 ms | 0.844 ms | 70.1% |
| `corpus/vacuum_parallel` | 14 | 2.1 | 0.067 ms | 0.069 ms | 0.034 ms | 0.141 ms | 0.030 ms | 0.113 ms | 92.9% |
| `corpus/varchar` | 22 | 1.3 | 0.072 ms | 0.078 ms | 0.036 ms | 0.170 ms | 0.030 ms | 0.125 ms | 100.0% |
| `corpus/window` | 378 | 68.5 | 3.542 ms | 3.952 ms | 1.477 ms | 8.577 ms | 1.361 ms | 5.615 ms | 78.8% |
| `corpus/with` | 304 | 43.3 | 2.801 ms | 3.039 ms | 1.129 ms | 6.438 ms | 1.023 ms | 4.188 ms | 86.2% |
| `corpus/write_parallel` | 22 | 1.4 | 0.085 ms | 0.088 ms | 0.038 ms | 0.157 ms | 0.033 ms | 0.134 ms | 90.9% |
| `corpus/xid` | 68 | 4.3 | 0.232 ms | 0.242 ms | 0.121 ms | 0.615 ms | 0.103 ms | 0.407 ms | 100.0% |
| `corpus/xml` | 250 | 28.2 | 1.070 ms | 1.116 ms | 0.549 ms | 2.447 ms | 0.475 ms | 0.815 ms | 54.8% |
| `corpus/xmlmap` | 40 | 2.9 | 0.173 ms | 0.179 ms | 0.084 ms | 0.393 ms | 0.073 ms | 0.360 ms | 97.5% |

</details>

## Stress fixtures

One generated statement each (`packages/pgtk-sql/fixtures/stress`), outside the corpus totals above. A blank time means that the engine does not accept the statement.

| Workload | Stmts | KiB | pgtk-sql | pgtk-sql (flat AST) | PostgreSQL 18.6 | pg_query.rs | pg_query.rs (raw parse) | sqlparser-rs | sqlparser coverage |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| `stress/insert_values_100` | 1 | 2.6 | 0.128 ms | 0.120 ms | 0.050 ms | 0.352 ms | 0.047 ms | 0.366 ms | 100.0% |
| `stress/insert_values_1000` | 1 | 29.0 | 1.147 ms | 1.111 ms | 0.450 ms | 3.409 ms | 0.426 ms | 3.517 ms | 100.0% |
| `stress/insert_values_10000` | 1 | 319.0 | 11.255 ms | 10.607 ms | 4.466 ms | 45.525 ms | 4.225 ms | 33.023 ms | 100.0% |
| `stress/bool_chain_10` | 1 | 0.1 | 0.021 ms | 0.015 ms | 0.005 ms | 0.060 ms | 0.004 ms | 0.052 ms | 100.0% |
| `stress/bool_chain_100` | 1 | 0.6 | 0.036 ms | 0.045 ms | 0.017 ms | 2.786 ms | 0.016 ms | 0.146 ms | 100.0% |
| `stress/bool_chain_1000` | 1 | 5.9 | 0.305 ms | 0.399 ms | 0.151 ms | 2.527 ms | 0.148 ms | 1.106 ms | 100.0% |
| `stress/select_list_100` | 1 | 0.5 | 0.044 ms | 0.049 ms | 0.019 ms | 0.213 ms | 0.018 ms | 0.112 ms | 100.0% |
| `stress/select_list_1000` | 1 | 5.8 | 0.332 ms | 0.426 ms | 0.163 ms | 2.236 ms | 0.159 ms | 0.978 ms | 100.0% |
| `stress/select_list_10000` | 1 | 67.3 | 3.423 ms | 4.237 ms | 1.667 ms | 35.903 ms | 1.631 ms | 9.694 ms | 100.0% |
| `stress/nested_subquery_5` | 1 | 0.1 | 0.019 ms | 0.018 ms | 0.005 ms | 0.063 ms | 0.004 ms | 0.035 ms | 100.0% |
| `stress/nested_subquery_10` | 1 | 0.2 | 0.017 ms | 0.020 ms | 0.006 ms | 0.050 ms | 0.005 ms | 0.042 ms | 100.0% |
| `stress/nested_subquery_15` | 1 | 0.3 | 0.022 ms | 0.027 ms | 0.008 ms | 3.072 ms | 0.007 ms | 0.055 ms | 100.0% |
| `stress/in_list_100` | 1 | 0.4 | 0.034 ms | 0.029 ms | 0.012 ms | 0.098 ms | 0.011 ms | 0.089 ms | 100.0% |
| `stress/in_list_1000` | 1 | 4.8 | 0.223 ms | 0.201 ms | 0.092 ms | 0.859 ms | 0.084 ms | 0.727 ms | 100.0% |
| `stress/in_list_10000` | 1 | 57.5 | 2.282 ms | 1.985 ms | 0.919 ms | 9.187 ms | 0.841 ms | 7.384 ms | 100.0% |
| `stress/lexical_mix_1000` | 1 | 49.4 | 0.638 ms | 0.636 ms | 0.312 ms | 2.309 ms | 0.299 ms | 1.902 ms | 100.0% |

## What each row times

- **pgtk-sql**: `Statement::parse`: lex, parse, the nested AST
- **pgtk-sql (flat AST)**: `Statement::parse_flat`: lex, parse, the flat AST
- **PostgreSQL 18.6**: `raw_parser()` of the pinned release, through pgtk-oracle (no tree comes back)
- **pg_query.rs**: `pg_query::parse`: the raw parser, the protobuf encoding in C and the decoding into Rust structs
- **pg_query.rs (raw parse)**: `pg_query::split_with_parser`: the raw parser alone, no tree comes back
- **sqlparser-rs**: `Parser::parse_sql` with `PostgreSqlDialect`

Each call parses one statement from a `&str` and drops its result. pgtk-sql's time includes its lexer. The PostgreSQL and pg_query rows include the copy into a C string. pg_query runs in a process of its own, because libpg_query and pgtk-oracle compile the same PostgreSQL C symbols; its rounds run after the in-process engines' rounds. The pg_query.rs row is what a user of `pg_query::parse` pays: most of its time is the protobuf encoding and decoding, which the raw-parse row leaves out. `data.json` holds every round.

Made by `packages/pgtk-sql-bench` ([README](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-bench)).

