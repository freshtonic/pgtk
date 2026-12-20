# Parser benchmark: pgtk-sql-v0.5.0

- **Run:** 2026-12-20T03:32:36Z, 31 timed rounds after one warm-up round
- **Commit:** [`7e33e47c`](https://github.com/freshtonic/pgtk/commit/7e33e47cc4329f8942cfd3d604deafbb14109e21)
- **Machine:** AMD EPYC 9V74 80-Core Processor, 4 cores, Ubuntu 26.04.1 LTS
- **Runner:** GitHub Actions runner GitHub Actions 1000010660 (Linux/X64, image ubuntu26 20261214.36.1) ([run](https://github.com/freshtonic/pgtk/actions/runs/50575505127))
- **Rust:** `rustc 1.99.0 (b940084d7 2026-09-28)`
- **Versions:** pgtk-sql 0.5.0 (target version pg18), PostgreSQL 18.6 (pgtk-oracle), pg_query 18.1.0 (libpg_query of PostgreSQL 18.6), sqlparser 0.64.0
- **Corpus:** the frozen PostgreSQL 17.9 regression corpus (`src/test/regress/sql`), one statement per call: 43,474 items, of which PostgreSQL accepts **43,122** (3.56 MiB). This is the full corpus.

Shared runners are noisy. Compare the engines of this run with each other, not the absolute numbers of two runs. Each round is one pass over every corpus file with every engine, in an order that rotates from round to round; a row gives the median round and the spread of the rounds.

## Full corpus

pgtk-sql, PostgreSQL and pg_query parse **all 43,122 statements** that PostgreSQL accepts. Before it times anything, the bench checks that they accept exactly the same statements as PostgreSQL. sqlparser accepts only a part of the corpus, so its row is timed on its own accepted subset and does not compare with the others: the chart hatches its bar, and its relative time is left out.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 100% | 108.60 ms | 108.34–108.96 ms (±0.3%) | 107.92–109.83 ms | 32.8 MiB/s | 1.00× |
| PostgreSQL 18.6 | 100% | 72.31 ms | 72.23–72.37 ms (±0.1%) | 72.11–72.64 ms | 49.3 MiB/s | 0.67× |
| pg_query.rs | 100% | 331.87 ms | 331.09–333.66 ms (±0.4%) | 329.69–338.64 ms | 10.7 MiB/s | 3.06× |
| pg_query.rs (raw parse) | 100% | 56.98 ms | 56.87–57.03 ms (±0.1%) | 56.38–57.29 ms | 62.5 MiB/s | 0.52× |
| sqlparser-rs (partial) | 91.8% (39,587 of 43,122) | 223.78 ms | 223.28–224.27 ms (±0.2%) | 222.68–226.67 ms | 14.5 MiB/s | n/a (own subset) |

![Throughput on the full corpus](full-corpus.svg)

## Head to head

All engines on the statements that every engine accepts, sqlparser among them: 39,587 of 43,122 statements (91.8%). This is the like-for-like comparison with sqlparser.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 91.8% (39,587 of 43,122) | 98.86 ms | 98.69–99.31 ms (±0.3%) | 98.35–100.39 ms | 32.7 MiB/s | 1.00× |
| PostgreSQL 18.6 | 91.8% (39,587 of 43,122) | 66.13 ms | 65.98–66.29 ms (±0.2%) | 65.82–67.48 ms | 48.9 MiB/s | 0.67× |
| pg_query.rs | 91.8% (39,587 of 43,122) | 306.63 ms | 305.68–307.39 ms (±0.3%) | 304.36–376.25 ms | 10.5 MiB/s | 3.10× |
| pg_query.rs (raw parse) | 91.8% (39,587 of 43,122) | 51.51 ms | 51.41–51.67 ms (±0.3%) | 51.07–52.86 ms | 62.8 MiB/s | 0.52× |
| sqlparser-rs | 91.8% (39,587 of 43,122) | 223.78 ms | 223.28–224.27 ms (±0.2%) | 222.68–226.67 ms | 14.5 MiB/s | 2.26× |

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

| Workload | Stmts | KiB | pgtk-sql | PostgreSQL 18.6 | pg_query.rs | pg_query.rs (raw parse) | sqlparser-rs | sqlparser coverage |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| `corpus/advisory_lock` | 22 | 2.2 | 0.127 ms | 0.085 ms | 0.280 ms | 0.044 ms | 0.293 ms | 100.0% |
| `corpus/aggregates` | 512 | 48.1 | 2.387 ms | 1.278 ms | 6.217 ms | 0.991 ms | 4.898 ms | 99.0% |
| `corpus/alter_generic` | 331 | 26.9 | 0.738 ms | 0.490 ms | 1.867 ms | 0.372 ms | 0.965 ms | 81.9% |
| `corpus/alter_operator` | 65 | 7.4 | 0.221 ms | 0.141 ms | 0.762 ms | 0.113 ms | 0.268 ms | 40.0% |
| `corpus/alter_table` | 1,651 | 110.3 | 3.512 ms | 2.400 ms | 8.978 ms | 1.816 ms | 6.040 ms | 93.4% |
| `corpus/amutils` | 10 | 4.1 | 0.128 ms | 0.063 ms | 0.384 ms | 0.057 ms | 0.316 ms | 100.0% |
| `corpus/arrays` | 483 | 29.4 | 1.407 ms | 0.847 ms | 4.269 ms | 0.671 ms | 2.865 ms | 90.1% |
| `corpus/async` | 11 | 0.7 | 0.016 ms | 0.015 ms | 0.046 ms | 0.011 ms | 0.039 ms | 100.0% |
| `corpus/bit` | 132 | 8.0 | 0.282 ms | 0.208 ms | 1.012 ms | 0.160 ms | 0.691 ms | 99.2% |
| `corpus/bitmapops` | 10 | 0.8 | 0.028 ms | 0.018 ms | 0.075 ms | 0.014 ms | 0.055 ms | 100.0% |
| `corpus/boolean` | 98 | 5.3 | 0.191 ms | 0.143 ms | 0.664 ms | 0.109 ms | 0.422 ms | 100.0% |
| `corpus/box` | 101 | 7.7 | 0.278 ms | 0.184 ms | 0.952 ms | 0.143 ms | 0.655 ms | 100.0% |
| `corpus/brin` | 66 | 10.9 | 0.313 ms | 0.193 ms | 1.019 ms | 0.164 ms | 0.715 ms | 93.9% |
| `corpus/brin_bloom` | 38 | 8.9 | 0.195 ms | 0.124 ms | 0.722 ms | 0.105 ms | 0.468 ms | 84.2% |
| `corpus/brin_multi` | 170 | 19.5 | 0.498 ms | 0.336 ms | 1.754 ms | 0.270 ms | 1.215 ms | 97.1% |
| `corpus/btree_index` | 92 | 8.9 | 0.243 ms | 0.161 ms | 0.716 ms | 0.129 ms | 0.506 ms | 94.6% |
| `corpus/case` | 64 | 6.1 | 0.215 ms | 0.128 ms | 0.623 ms | 0.104 ms | 0.466 ms | 100.0% |
| `corpus/char` | 32 | 1.7 | 0.061 ms | 0.045 ms | 0.196 ms | 0.034 ms | 0.127 ms | 100.0% |
| `corpus/circle` | 22 | 1.2 | 0.049 ms | 0.033 ms | 0.144 ms | 0.025 ms | 0.111 ms | 100.0% |
| `corpus/cluster` | 204 | 12.1 | 0.454 ms | 0.306 ms | 1.331 ms | 0.236 ms | 0.914 ms | 88.2% |
| `corpus/collate` | 143 | 10.6 | 0.419 ms | 0.260 ms | 1.291 ms | 0.211 ms | 0.904 ms | 97.2% |
| `corpus/combocid` | 62 | 2.6 | 0.097 ms | 0.076 ms | 0.305 ms | 0.056 ms | 0.210 ms | 100.0% |
| `corpus/comments` | 6 | 1.0 | 0.011 ms | 0.011 ms | 0.026 ms | 0.009 ms | 0.024 ms | 100.0% |
| `corpus/compression` | 87 | 4.9 | 0.187 ms | 0.129 ms | 0.491 ms | 0.098 ms | 0.316 ms | 77.0% |
| `corpus/constraints` | 315 | 18.0 | 0.618 ms | 0.435 ms | 1.699 ms | 0.330 ms | 1.183 ms | 93.0% |
| `corpus/conversion` | 63 | 12.6 | 0.290 ms | 0.176 ms | 0.899 ms | 0.150 ms | 0.417 ms | 38.1% |
| `corpus/copy` | 77 | 6.7 | 0.193 ms | 0.128 ms | 0.477 ms | 0.101 ms | 0.288 ms | 81.8% |
| `corpus/copy2` | 198 | 8.7 | 0.299 ms | 0.233 ms | 0.803 ms | 0.169 ms | 0.421 ms | 86.4% |
| `corpus/copydml` | 59 | 3.6 | 0.112 ms | 0.078 ms | 0.261 ms | 0.058 ms | 0.217 ms | 100.0% |
| `corpus/copyselect` | 31 | 1.6 | 0.067 ms | 0.044 ms | 0.188 ms | 0.033 ms | 0.134 ms | 100.0% |
| `corpus/create_aggregate` | 59 | 8.0 | 0.268 ms | 0.137 ms | 0.679 ms | 0.116 ms | 0.248 ms | 71.2% |
| `corpus/create_am` | 138 | 13.7 | 0.423 ms | 0.259 ms | 1.172 ms | 0.211 ms | 0.698 ms | 70.3% |
| `corpus/create_cast` | 24 | 2.2 | 0.072 ms | 0.045 ms | 0.203 ms | 0.037 ms | 0.101 ms | 70.8% |
| `corpus/create_function_c` | 2 | 0.3 | 0.006 ms | 0.005 ms | 0.019 ms | 0.004 ms | 0.009 ms | 100.0% |
| `corpus/create_function_sql` | 148 | 12.1 | 0.379 ms | 0.251 ms | 1.227 ms | 0.199 ms | 0.704 ms | 95.9% |
| `corpus/create_index` | 606 | 46.3 | 1.403 ms | 0.978 ms | 4.273 ms | 0.761 ms | 2.925 ms | 86.0% |
| `corpus/create_index_spgist` | 202 | 16.3 | 0.518 ms | 0.357 ms | 1.840 ms | 0.275 ms | 1.367 ms | 100.0% |
| `corpus/create_misc` | 88 | 5.6 | 0.233 ms | 0.140 ms | 0.651 ms | 0.112 ms | 0.420 ms | 89.8% |
| `corpus/create_operator` | 88 | 6.4 | 0.187 ms | 0.132 ms | 0.496 ms | 0.100 ms | 0.166 ms | 71.6% |
| `corpus/create_procedure` | 107 | 5.3 | 0.211 ms | 0.147 ms | 0.624 ms | 0.111 ms | 0.235 ms | 73.8% |
| `corpus/create_role` | 137 | 8.5 | 0.174 ms | 0.159 ms | 0.433 ms | 0.115 ms | 0.264 ms | 97.8% |
| `corpus/create_schema` | 27 | 2.8 | 0.060 ms | 0.043 ms | 0.116 ms | 0.034 ms | 0.014 ms | 33.3% |
| `corpus/create_table` | 323 | 27.6 | 0.800 ms | 0.528 ms | 1.923 ms | 0.414 ms | 1.692 ms | 96.0% |
| `corpus/create_table_like` | 144 | 8.5 | 0.312 ms | 0.212 ms | 0.837 ms | 0.164 ms | 0.445 ms | 75.0% |
| `corpus/create_type` | 80 | 7.3 | 0.216 ms | 0.139 ms | 0.608 ms | 0.112 ms | 0.318 ms | 90.0% |
| `corpus/create_view` | 305 | 24.5 | 1.006 ms | 0.602 ms | 3.023 ms | 0.491 ms | 1.901 ms | 97.4% |
| `corpus/database` | 16 | 0.9 | 0.034 ms | 0.023 ms | 0.069 ms | 0.017 ms | 0.025 ms | 50.0% |
| `corpus/date` | 270 | 11.3 | 0.343 ms | 0.315 ms | 1.462 ms | 0.225 ms | 0.896 ms | 100.0% |
| `corpus/dbsize` | 25 | 3.0 | 0.094 ms | 0.058 ms | 0.352 ms | 0.049 ms | 0.235 ms | 100.0% |
| `corpus/delete` | 10 | 0.6 | 0.030 ms | 0.018 ms | 0.078 ms | 0.014 ms | 0.058 ms | 100.0% |
| `corpus/dependency` | 62 | 3.3 | 0.115 ms | 0.080 ms | 0.248 ms | 0.058 ms | 0.137 ms | 82.3% |
| `corpus/domain` | 461 | 24.6 | 0.943 ms | 0.645 ms | 2.633 ms | 0.486 ms | 1.381 ms | 76.8% |
| `corpus/drop_if_exists` | 161 | 8.4 | 0.241 ms | 0.194 ms | 0.649 ms | 0.139 ms | 0.232 ms | 67.7% |
| `corpus/drop_operator` | 12 | 1.3 | 0.050 ms | 0.028 ms | 0.158 ms | 0.023 ms | 0.068 ms | 50.0% |
| `corpus/encoding` | 59 | 7.8 | 0.185 ms | 0.128 ms | 0.583 ms | 0.104 ms | 0.498 ms | 98.3% |
| `corpus/enum` | 170 | 9.2 | 0.296 ms | 0.225 ms | 0.858 ms | 0.166 ms | 0.590 ms | 100.0% |
| `corpus/equivclass` | 79 | 8.0 | 0.293 ms | 0.167 ms | 0.935 ms | 0.138 ms | 0.601 ms | 94.9% |
| `corpus/errors` | 44 | 2.7 | 0.083 ms | 0.061 ms | 0.223 ms | 0.046 ms | 0.132 ms | 90.9% |
| `corpus/euc_kr` | 1 | 0.1 | 0.006 ms | 0.003 ms | 0.014 ms | 0.003 ms | 0.013 ms | 100.0% |
| `corpus/event_trigger` | 229 | 21.1 | 0.503 ms | 0.347 ms | 1.116 ms | 0.268 ms | 0.560 ms | 62.4% |
| `corpus/event_trigger_login` | 10 | 0.6 | 0.019 ms | 0.013 ms | 0.043 ms | 0.010 ms | 0.024 ms | 70.0% |
| `corpus/explain` | 50 | 5.2 | 0.087 ms | 0.078 ms | 0.250 ms | 0.062 ms | 0.214 ms | 100.0% |
| `corpus/expressions` | 71 | 6.1 | 0.241 ms | 0.143 ms | 0.745 ms | 0.116 ms | 0.493 ms | 97.2% |
| `corpus/fast_default` | 269 | 17.3 | 0.659 ms | 0.422 ms | 1.851 ms | 0.330 ms | 1.266 ms | 98.1% |
| `corpus/float4` | 100 | 11.2 | 0.295 ms | 0.186 ms | 1.046 ms | 0.151 ms | 0.716 ms | 96.0% |
| `corpus/float8` | 169 | 15.9 | 0.485 ms | 0.306 ms | 1.682 ms | 0.243 ms | 1.170 ms | 97.6% |
| `corpus/foreign_data` | 526 | 32.2 | 0.982 ms | 0.681 ms | 2.216 ms | 0.509 ms | 1.294 ms | 71.5% |
| `corpus/foreign_key` | 1,151 | 79.3 | 2.388 ms | 1.665 ms | 6.550 ms | 1.273 ms | 4.654 ms | 96.9% |
| `corpus/functional_deps` | 40 | 5.1 | 0.202 ms | 0.107 ms | 0.601 ms | 0.093 ms | 0.426 ms | 100.0% |
| `corpus/generated` | 118 | 7.3 | 0.300 ms | 0.190 ms | 0.879 ms | 0.150 ms | 0.618 ms | 98.3% |
| `corpus/geometry` | 162 | 14.2 | 0.637 ms | 0.358 ms | 2.081 ms | 0.292 ms | 1.483 ms | 100.0% |
| `corpus/gin` | 59 | 5.3 | 0.188 ms | 0.117 ms | 0.552 ms | 0.094 ms | 0.387 ms | 98.3% |
| `corpus/gist` | 62 | 6.1 | 0.243 ms | 0.143 ms | 0.746 ms | 0.118 ms | 0.635 ms | 93.5% |
| `corpus/groupingsets` | 171 | 20.1 | 1.026 ms | 0.504 ms | 3.147 ms | 0.435 ms | 2.239 ms | 93.6% |
| `corpus/guc` | 214 | 9.5 | 0.280 ms | 0.243 ms | 0.786 ms | 0.176 ms | 0.562 ms | 100.0% |
| `corpus/hash_func` | 41 | 12.0 | 0.452 ms | 0.222 ms | 1.680 ms | 0.202 ms | 1.076 ms | 100.0% |
| `corpus/hash_index` | 96 | 7.7 | 0.222 ms | 0.150 ms | 0.610 ms | 0.119 ms | 0.431 ms | 91.7% |
| `corpus/hash_part` | 28 | 2.8 | 0.089 ms | 0.056 ms | 0.249 ms | 0.046 ms | 0.150 ms | 75.0% |
| `corpus/horology` | 330 | 23.5 | 0.607 ms | 0.490 ms | 2.256 ms | 0.375 ms | 1.445 ms | 98.2% |
| `corpus/identity` | 270 | 19.0 | 0.625 ms | 0.406 ms | 1.592 ms | 0.315 ms | 1.080 ms | 89.6% |
| `corpus/incremental_sort` | 119 | 12.4 | 0.390 ms | 0.234 ms | 1.237 ms | 0.192 ms | 0.884 ms | 100.0% |
| `corpus/index_including` | 135 | 10.1 | 0.421 ms | 0.250 ms | 1.318 ms | 0.200 ms | 0.885 ms | 96.3% |
| `corpus/index_including_gist` | 50 | 3.6 | 0.168 ms | 0.099 ms | 0.603 ms | 0.081 ms | 0.408 ms | 98.0% |
| `corpus/indexing` | 560 | 43.6 | 1.325 ms | 0.888 ms | 3.791 ms | 0.691 ms | 2.850 ms | 92.1% |
| `corpus/indirect_toast` | 27 | 2.7 | 0.096 ms | 0.057 ms | 0.276 ms | 0.047 ms | 0.187 ms | 92.6% |
| `corpus/inet` | 109 | 6.8 | 0.262 ms | 0.179 ms | 0.939 ms | 0.138 ms | 0.624 ms | 100.0% |
| `corpus/infinite_recurse` | 2 | 0.6 | 0.007 ms | 0.005 ms | 0.015 ms | 0.004 ms | 0.010 ms | 100.0% |
| `corpus/inherit` | 677 | 46.3 | 1.742 ms | 1.100 ms | 5.240 ms | 0.863 ms | 3.803 ms | 99.6% |
| `corpus/init_privs` | 4 | 0.3 | 0.010 ms | 0.007 ms | 0.024 ms | 0.005 ms | 0.016 ms | 100.0% |
| `corpus/insert` | 387 | 27.4 | 0.942 ms | 0.596 ms | 2.474 ms | 0.464 ms | 1.698 ms | 91.5% |
| `corpus/insert_conflict` | 257 | 27.8 | 0.774 ms | 0.484 ms | 2.039 ms | 0.391 ms | 1.359 ms | 89.5% |
| `corpus/int2` | 76 | 3.6 | 0.170 ms | 0.112 ms | 0.608 ms | 0.086 ms | 0.357 ms | 100.0% |
| `corpus/int4` | 94 | 5.2 | 0.237 ms | 0.149 ms | 0.874 ms | 0.117 ms | 0.535 ms | 100.0% |
| `corpus/int8` | 167 | 10.0 | 0.382 ms | 0.257 ms | 1.424 ms | 0.199 ms | 0.919 ms | 100.0% |
| `corpus/interval` | 442 | 29.8 | 0.735 ms | 0.624 ms | 3.022 ms | 0.472 ms | 1.922 ms | 100.0% |
| `corpus/join` | 722 | 84.3 | 3.618 ms | 1.839 ms | 11.094 ms | 1.568 ms | 8.254 ms | 99.6% |
| `corpus/join_hash` | 279 | 22.0 | 0.614 ms | 0.413 ms | 1.816 ms | 0.321 ms | 1.365 ms | 100.0% |
| `corpus/json` | 406 | 29.1 | 0.917 ms | 0.676 ms | 3.426 ms | 0.527 ms | 2.248 ms | 95.1% |
| `corpus/json_encoding` | 43 | 3.2 | 0.061 ms | 0.062 ms | 0.256 ms | 0.046 ms | 0.146 ms | 100.0% |
| `corpus/jsonb` | 855 | 54.3 | 1.686 ms | 1.282 ms | 6.046 ms | 0.968 ms | 3.976 ms | 93.2% |
| `corpus/jsonb_jsonpath` | 766 | 58.2 | 1.144 ms | 1.048 ms | 4.359 ms | 0.790 ms | 3.751 ms | 100.0% |
| `corpus/jsonpath` | 224 | 8.1 | 0.233 ms | 0.240 ms | 0.948 ms | 0.162 ms | 0.603 ms | 100.0% |
| `corpus/jsonpath_encoding` | 31 | 2.1 | 0.038 ms | 0.039 ms | 0.136 ms | 0.029 ms | 0.095 ms | 100.0% |
| `corpus/largeobject` | 109 | 6.7 | 0.183 ms | 0.143 ms | 0.561 ms | 0.105 ms | 0.438 ms | 96.3% |
| `corpus/limit` | 78 | 5.5 | 0.223 ms | 0.137 ms | 0.640 ms | 0.109 ms | 0.468 ms | 97.4% |
| `corpus/line` | 35 | 1.8 | 0.057 ms | 0.045 ms | 0.191 ms | 0.034 ms | 0.139 ms | 100.0% |
| `corpus/lock` | 130 | 6.0 | 0.179 ms | 0.147 ms | 0.502 ms | 0.106 ms | 0.321 ms | 100.0% |
| `corpus/lseg` | 16 | 0.8 | 0.026 ms | 0.020 ms | 0.079 ms | 0.015 ms | 0.062 ms | 100.0% |
| `corpus/macaddr` | 30 | 1.8 | 0.056 ms | 0.042 ms | 0.188 ms | 0.032 ms | 0.136 ms | 100.0% |
| `corpus/macaddr8` | 63 | 3.8 | 0.096 ms | 0.081 ms | 0.359 ms | 0.060 ms | 0.247 ms | 100.0% |
| `corpus/maintain_every` | 16 | 0.9 | 0.026 ms | 0.020 ms | 0.064 ms | 0.015 ms | 0.047 ms | 100.0% |
| `corpus/matview` | 179 | 12.2 | 0.387 ms | 0.273 ms | 1.070 ms | 0.211 ms | 0.636 ms | 89.4% |
| `corpus/md5` | 14 | 1.3 | 0.030 ms | 0.022 ms | 0.103 ms | 0.017 ms | 0.076 ms | 100.0% |
| `corpus/memoize` | 69 | 6.7 | 0.185 ms | 0.120 ms | 0.508 ms | 0.097 ms | 0.394 ms | 98.6% |
| `corpus/merge` | 563 | 48.2 | 1.568 ms | 0.970 ms | 4.527 ms | 0.773 ms | 3.050 ms | 96.8% |
| `corpus/misc` | 55 | 5.9 | 0.184 ms | 0.113 ms | 0.546 ms | 0.094 ms | 0.390 ms | 98.2% |
| `corpus/misc_functions` | 112 | 8.2 | 0.276 ms | 0.186 ms | 0.872 ms | 0.147 ms | 0.582 ms | 89.3% |
| `corpus/misc_sanity` | 5 | 1.8 | 0.042 ms | 0.024 ms | 0.148 ms | 0.022 ms | 0.098 ms | 100.0% |
| `corpus/money` | 109 | 4.2 | 0.165 ms | 0.135 ms | 0.628 ms | 0.097 ms | 0.393 ms | 100.0% |
| `corpus/multirangetypes` | 605 | 40.8 | 1.533 ms | 1.058 ms | 5.304 ms | 0.805 ms | 4.193 ms | 99.0% |
| `corpus/mvcc` | 9 | 1.2 | 0.018 ms | 0.015 ms | 0.040 ms | 0.011 ms | 0.027 ms | 88.9% |
| `corpus/name` | 40 | 3.1 | 0.086 ms | 0.063 ms | 0.275 ms | 0.050 ms | 0.200 ms | 97.5% |
| `corpus/namespace` | 41 | 2.7 | 0.092 ms | 0.061 ms | 0.219 ms | 0.047 ms | 0.123 ms | 87.8% |
| `corpus/numeric` | 1,018 | 59.8 | 1.965 ms | 1.433 ms | 6.825 ms | 1.086 ms | 5.036 ms | 99.2% |
| `corpus/numeric_big` | 552 | 297.2 | 1.355 ms | 1.445 ms | 5.002 ms | 1.263 ms | 4.164 ms | 98.6% |
| `corpus/numerology` | 62 | 3.0 | 0.118 ms | 0.094 ms | 0.371 ms | 0.072 ms | 0.282 ms | 98.4% |
| `corpus/object_address` | 81 | 13.0 | 0.335 ms | 0.201 ms | 0.917 ms | 0.171 ms | 0.502 ms | 82.7% |
| `corpus/oid` | 37 | 1.7 | 0.066 ms | 0.049 ms | 0.223 ms | 0.038 ms | 0.157 ms | 100.0% |
| `corpus/oidjoins` | 1 | 1.5 | 0.002 ms | 0.005 ms | 0.009 ms | 0.005 ms |  | 0.0% |
| `corpus/opr_sanity` | 130 | 52.1 | 1.356 ms | 0.712 ms | 5.169 ms | 0.658 ms | 3.510 ms | 100.0% |
| `corpus/partition_aggregate` | 135 | 16.7 | 0.631 ms | 0.347 ms | 2.084 ms | 0.293 ms | 1.562 ms | 100.0% |
| `corpus/partition_info` | 73 | 5.3 | 0.157 ms | 0.113 ms | 0.525 ms | 0.088 ms | 0.344 ms | 87.7% |
| `corpus/partition_join` | 600 | 64.2 | 2.845 ms | 1.476 ms | 10.004 ms | 1.246 ms | 6.964 ms | 99.7% |
| `corpus/partition_prune` | 697 | 55.4 | 1.897 ms | 1.217 ms | 5.883 ms | 0.950 ms | 4.440 ms | 98.4% |
| `corpus/password` | 45 | 3.5 | 0.071 ms | 0.060 ms | 0.196 ms | 0.045 ms | 0.141 ms | 100.0% |
| `corpus/path` | 23 | 1.2 | 0.039 ms | 0.031 ms | 0.121 ms | 0.023 ms | 0.092 ms | 100.0% |
| `corpus/pg_lsn` | 31 | 1.8 | 0.072 ms | 0.052 ms | 0.271 ms | 0.039 ms | 0.162 ms | 100.0% |
| `corpus/plancache` | 97 | 5.5 | 0.171 ms | 0.129 ms | 0.469 ms | 0.095 ms | 0.338 ms | 97.9% |
| `corpus/plpgsql` | 941 | 117.9 | 1.966 ms | 1.524 ms | 5.957 ms | 1.188 ms | 3.794 ms | 93.9% |
| `corpus/point` | 43 | 3.1 | 0.127 ms | 0.080 ms | 0.391 ms | 0.063 ms | 0.268 ms | 100.0% |
| `corpus/polygon` | 62 | 5.3 | 0.162 ms | 0.110 ms | 0.560 ms | 0.086 ms | 0.382 ms | 100.0% |
| `corpus/polymorphism` | 423 | 36.8 | 1.250 ms | 0.768 ms | 4.040 ms | 0.621 ms | 2.470 ms | 95.7% |
| `corpus/portals` | 349 | 13.6 | 0.457 ms | 0.391 ms | 1.262 ms | 0.268 ms | 0.776 ms | 87.1% |
| `corpus/portals_p2` | 41 | 1.2 | 0.038 ms | 0.039 ms | 0.133 ms | 0.025 ms | 0.089 ms | 100.0% |
| `corpus/predicate` | 42 | 5.3 | 0.143 ms | 0.084 ms | 0.423 ms | 0.069 ms | 0.307 ms | 100.0% |
| `corpus/prepare` | 33 | 2.2 | 0.085 ms | 0.056 ms | 0.261 ms | 0.044 ms | 0.161 ms | 93.9% |
| `corpus/prepared_xacts` | 83 | 3.8 | 0.103 ms | 0.096 ms | 0.337 ms | 0.068 ms | 0.206 ms | 81.9% |
| `corpus/privileges` | 1,216 | 70.3 | 2.230 ms | 1.617 ms | 6.215 ms | 1.197 ms | 4.187 ms | 92.4% |
| `corpus/psql` | 164 | 4.0 | 0.159 ms | 0.153 ms | 0.435 ms | 0.101 ms | 0.276 ms | 96.3% |
| `corpus/psql_crosstab` | 8 | 0.8 | 0.037 ms | 0.021 ms | 0.100 ms | 0.017 ms | 0.040 ms | 87.5% |
| `corpus/publication` | 646 | 45.8 | 1.065 ms | 0.847 ms | 2.589 ms | 0.631 ms | 1.084 ms | 56.8% |
| `corpus/random` | 48 | 9.0 | 0.218 ms | 0.127 ms | 0.684 ms | 0.110 ms | 0.538 ms | 100.0% |
| `corpus/rangefuncs` | 428 | 32.6 | 1.282 ms | 0.762 ms | 4.077 ms | 0.610 ms | 2.246 ms | 93.5% |
| `corpus/rangetypes` | 407 | 26.9 | 1.008 ms | 0.684 ms | 3.275 ms | 0.527 ms | 2.555 ms | 99.8% |
| `corpus/regex` | 105 | 5.7 | 0.150 ms | 0.146 ms | 0.591 ms | 0.106 ms | 0.447 ms | 100.0% |
| `corpus/regproc` | 105 | 4.7 | 0.143 ms | 0.131 ms | 0.542 ms | 0.096 ms | 0.416 ms | 100.0% |
| `corpus/reindex_catalog` | 20 | 1.4 | 0.017 ms | 0.021 ms | 0.040 ms | 0.014 ms | 0.005 ms | 15.0% |
| `corpus/reloptions` | 62 | 5.3 | 0.156 ms | 0.103 ms | 0.430 ms | 0.083 ms | 0.310 ms | 91.9% |
| `corpus/replica_identity` | 56 | 5.3 | 0.117 ms | 0.085 ms | 0.307 ms | 0.066 ms | 0.239 ms | 98.2% |
| `corpus/returning` | 77 | 4.5 | 0.224 ms | 0.130 ms | 0.656 ms | 0.104 ms | 0.435 ms | 100.0% |
| `corpus/roleattributes` | 80 | 8.8 | 0.189 ms | 0.141 ms | 0.864 ms | 0.113 ms | 0.499 ms | 98.8% |
| `corpus/rowsecurity` | 773 | 55.9 | 1.682 ms | 1.167 ms | 5.017 ms | 0.892 ms | 3.633 ms | 99.1% |
| `corpus/rowtypes` | 237 | 17.8 | 0.777 ms | 0.465 ms | 2.312 ms | 0.367 ms | 1.643 ms | 86.5% |
| `corpus/rules` | 618 | 42.0 | 1.452 ms | 0.961 ms | 4.198 ms | 0.748 ms | 3.034 ms | 97.7% |
| `corpus/sanity_check` | 3 | 0.8 | 0.028 ms | 0.015 ms | 0.092 ms | 0.013 ms | 0.065 ms | 100.0% |
| `corpus/security_label` | 28 | 1.4 | 0.045 ms | 0.034 ms | 0.099 ms | 0.024 ms | 0.042 ms | 67.9% |
| `corpus/select` | 87 | 7.7 | 0.265 ms | 0.161 ms | 0.836 ms | 0.130 ms | 0.588 ms | 100.0% |
| `corpus/select_distinct` | 76 | 5.5 | 0.161 ms | 0.115 ms | 0.501 ms | 0.090 ms | 0.374 ms | 100.0% |
| `corpus/select_distinct_on` | 8 | 1.3 | 0.038 ms | 0.022 ms | 0.122 ms | 0.019 ms | 0.089 ms | 100.0% |
| `corpus/select_having` | 23 | 1.6 | 0.070 ms | 0.042 ms | 0.231 ms | 0.034 ms | 0.170 ms | 100.0% |
| `corpus/select_implicit` | 44 | 5.1 | 0.138 ms | 0.088 ms | 0.461 ms | 0.072 ms | 0.352 ms | 100.0% |
| `corpus/select_into` | 67 | 4.7 | 0.160 ms | 0.105 ms | 0.416 ms | 0.082 ms | 0.204 ms | 74.6% |
| `corpus/select_parallel` | 235 | 17.0 | 0.613 ms | 0.386 ms | 1.743 ms | 0.303 ms | 1.271 ms | 99.6% |
| `corpus/select_views` | 52 | 5.1 | 0.146 ms | 0.094 ms | 0.435 ms | 0.074 ms | 0.316 ms | 98.1% |
| `corpus/sequence` | 260 | 11.5 | 0.376 ms | 0.309 ms | 1.108 ms | 0.221 ms | 0.686 ms | 86.5% |
| `corpus/spgist` | 31 | 3.4 | 0.125 ms | 0.072 ms | 0.346 ms | 0.059 ms | 0.258 ms | 93.5% |
| `corpus/sqljson` | 214 | 17.6 | 0.717 ms | 0.435 ms | 2.070 ms | 0.351 ms | 0.910 ms | 57.9% |
| `corpus/sqljson_jsontable` | 113 | 17.2 | 0.576 ms | 0.318 ms | 1.604 ms | 0.273 ms | 0.274 ms | 46.0% |
| `corpus/sqljson_queryfuncs` | 299 | 24.7 | 0.768 ms | 0.534 ms | 2.408 ms | 0.429 ms | 0.617 ms | 39.1% |
| `corpus/stats` | 318 | 19.1 | 0.500 ms | 0.407 ms | 1.463 ms | 0.298 ms | 1.037 ms | 97.2% |
| `corpus/stats_ext` | 811 | 76.8 | 1.732 ms | 1.262 ms | 6.129 ms | 0.984 ms | 3.149 ms | 82.2% |
| `corpus/strings` | 437 | 28.1 | 0.911 ms | 0.674 ms | 3.002 ms | 0.523 ms | 2.337 ms | 94.5% |
| `corpus/subscription` | 155 | 12.5 | 0.250 ms | 0.193 ms | 0.551 ms | 0.145 ms | 0.114 ms | 33.5% |
| `corpus/subselect` | 269 | 30.2 | 1.249 ms | 0.658 ms | 3.610 ms | 0.556 ms | 2.744 ms | 98.5% |
| `corpus/sysviews` | 27 | 3.4 | 0.083 ms | 0.056 ms | 0.248 ms | 0.046 ms | 0.190 ms | 100.0% |
| `corpus/tablesample` | 55 | 3.9 | 0.144 ms | 0.090 ms | 0.403 ms | 0.071 ms | 0.295 ms | 96.4% |
| `corpus/tablespace` | 200 | 17.0 | 0.460 ms | 0.316 ms | 1.115 ms | 0.246 ms | 0.680 ms | 64.0% |
| `corpus/temp` | 161 | 7.8 | 0.228 ms | 0.187 ms | 0.609 ms | 0.134 ms | 0.419 ms | 91.3% |
| `corpus/test_setup` | 60 | 5.0 | 0.176 ms | 0.108 ms | 0.440 ms | 0.087 ms | 0.245 ms | 76.7% |
| `corpus/text` | 73 | 3.9 | 0.159 ms | 0.116 ms | 0.507 ms | 0.090 ms | 0.357 ms | 80.8% |
| `corpus/tid` | 41 | 2.1 | 0.078 ms | 0.058 ms | 0.237 ms | 0.045 ms | 0.168 ms | 100.0% |
| `corpus/tidrangescan` | 45 | 3.1 | 0.118 ms | 0.075 ms | 0.394 ms | 0.060 ms | 0.263 ms | 88.9% |
| `corpus/tidscan` | 49 | 3.5 | 0.142 ms | 0.084 ms | 0.464 ms | 0.068 ms | 0.270 ms | 93.9% |
| `corpus/time` | 44 | 2.9 | 0.071 ms | 0.061 ms | 0.270 ms | 0.047 ms | 0.180 ms | 100.0% |
| `corpus/timestamp` | 169 | 15.4 | 0.378 ms | 0.276 ms | 1.339 ms | 0.220 ms | 0.965 ms | 100.0% |
| `corpus/timestamptz` | 361 | 26.9 | 0.621 ms | 0.505 ms | 2.298 ms | 0.383 ms | 1.612 ms | 98.3% |
| `corpus/timetz` | 57 | 4.3 | 0.099 ms | 0.081 ms | 0.361 ms | 0.062 ms | 0.233 ms | 96.5% |
| `corpus/transactions` | 433 | 15.6 | 0.425 ms | 0.425 ms | 1.301 ms | 0.286 ms | 0.810 ms | 96.1% |
| `corpus/triggers` | 1,043 | 94.9 | 2.336 ms | 1.624 ms | 6.014 ms | 1.263 ms | 4.372 ms | 94.2% |
| `corpus/truncate` | 193 | 9.3 | 0.302 ms | 0.232 ms | 0.845 ms | 0.169 ms | 0.581 ms | 98.4% |
| `corpus/tsdicts` | 126 | 9.6 | 0.232 ms | 0.180 ms | 0.708 ms | 0.139 ms | 0.540 ms | 88.1% |
| `corpus/tsearch` | 408 | 33.9 | 0.845 ms | 0.654 ms | 2.948 ms | 0.503 ms | 2.290 ms | 96.6% |
| `corpus/tsrf` | 74 | 7.6 | 0.330 ms | 0.180 ms | 0.967 ms | 0.153 ms | 0.791 ms | 98.6% |
| `corpus/tstypes` | 223 | 12.8 | 0.394 ms | 0.322 ms | 1.429 ms | 0.238 ms | 1.015 ms | 100.0% |
| `corpus/tuplesort` | 103 | 9.8 | 0.258 ms | 0.176 ms | 0.792 ms | 0.141 ms | 0.603 ms | 84.5% |
| `corpus/txid` | 34 | 2.3 | 0.060 ms | 0.047 ms | 0.189 ms | 0.036 ms | 0.136 ms | 100.0% |
| `corpus/type_sanity` | 60 | 17.1 | 0.541 ms | 0.276 ms | 2.008 ms | 0.252 ms | 1.352 ms | 100.0% |
| `corpus/typed_table` | 28 | 1.6 | 0.079 ms | 0.047 ms | 0.173 ms | 0.037 ms | 0.063 ms | 60.7% |
| `corpus/unicode` | 16 | 1.2 | 0.051 ms | 0.032 ms | 0.154 ms | 0.026 ms | 0.110 ms | 100.0% |
| `corpus/union` | 191 | 17.6 | 0.771 ms | 0.420 ms | 2.241 ms | 0.350 ms | 1.887 ms | 99.0% |
| `corpus/updatable_views` | 1,100 | 74.5 | 2.784 ms | 1.729 ms | 8.218 ms | 1.344 ms | 5.729 ms | 97.9% |
| `corpus/update` | 257 | 24.2 | 0.731 ms | 0.454 ms | 2.263 ms | 0.367 ms | 1.445 ms | 99.2% |
| `corpus/uuid` | 44 | 3.7 | 0.103 ms | 0.070 ms | 0.289 ms | 0.056 ms | 0.224 ms | 100.0% |
| `corpus/vacuum` | 291 | 14.1 | 0.461 ms | 0.361 ms | 1.289 ms | 0.260 ms | 0.638 ms | 70.1% |
| `corpus/vacuum_parallel` | 14 | 2.1 | 0.040 ms | 0.028 ms | 0.111 ms | 0.023 ms | 0.084 ms | 92.9% |
| `corpus/varchar` | 22 | 1.3 | 0.043 ms | 0.031 ms | 0.137 ms | 0.024 ms | 0.096 ms | 100.0% |
| `corpus/window` | 378 | 68.5 | 2.254 ms | 1.194 ms | 6.932 ms | 1.041 ms | 4.330 ms | 78.8% |
| `corpus/with` | 304 | 43.3 | 1.705 ms | 0.907 ms | 5.134 ms | 0.782 ms | 3.149 ms | 86.2% |
| `corpus/write_parallel` | 22 | 1.4 | 0.053 ms | 0.033 ms | 0.129 ms | 0.026 ms | 0.102 ms | 90.9% |
| `corpus/xid` | 68 | 4.3 | 0.144 ms | 0.105 ms | 0.497 ms | 0.082 ms | 0.319 ms | 100.0% |
| `corpus/xml` | 250 | 28.2 | 0.680 ms | 0.476 ms | 1.985 ms | 0.386 ms | 0.643 ms | 54.8% |
| `corpus/xmlmap` | 40 | 2.9 | 0.111 ms | 0.073 ms | 0.320 ms | 0.058 ms | 0.282 ms | 97.5% |

</details>

## Stress fixtures

One generated statement each (`packages/pgtk-sql/fixtures/stress`), outside the corpus totals above. A blank time means that the engine does not accept the statement.

| Workload | Stmts | KiB | pgtk-sql | PostgreSQL 18.6 | pg_query.rs | pg_query.rs (raw parse) | sqlparser-rs | sqlparser coverage |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| `stress/insert_values_100` | 1 | 2.6 | 0.082 ms | 0.039 ms | 0.301 ms | 0.037 ms | 0.295 ms | 100.0% |
| `stress/insert_values_1000` | 1 | 29.0 | 0.762 ms | 0.329 ms | 2.825 ms | 0.310 ms | 2.789 ms | 100.0% |
| `stress/insert_values_10000` | 1 | 319.0 | 7.165 ms | 3.332 ms | 40.940 ms | 3.113 ms | 26.560 ms | 100.0% |
| `stress/bool_chain_10` | 1 | 0.1 | 0.012 ms | 0.005 ms | 0.064 ms | 0.005 ms | 0.044 ms | 100.0% |
| `stress/bool_chain_100` | 1 | 0.6 | 0.025 ms | 0.013 ms | 2.672 ms | 0.012 ms | 0.117 ms | 100.0% |
| `stress/bool_chain_1000` | 1 | 5.9 | 0.214 ms | 0.111 ms | 2.297 ms | 0.102 ms | 0.905 ms | 100.0% |
| `stress/select_list_100` | 1 | 0.5 | 0.029 ms | 0.015 ms | 0.186 ms | 0.014 ms | 0.092 ms | 100.0% |
| `stress/select_list_1000` | 1 | 5.8 | 0.234 ms | 0.119 ms | 1.963 ms | 0.112 ms | 0.801 ms | 100.0% |
| `stress/select_list_10000` | 1 | 67.3 | 2.366 ms | 1.199 ms | 32.950 ms | 1.157 ms | 7.684 ms | 100.0% |
| `stress/nested_subquery_5` | 1 | 0.1 | 0.013 ms | 0.004 ms | 0.064 ms | 0.004 ms | 0.036 ms | 100.0% |
| `stress/nested_subquery_10` | 1 | 0.2 | 0.011 ms | 0.005 ms | 0.044 ms | 0.004 ms | 0.042 ms | 100.0% |
| `stress/nested_subquery_15` | 1 | 0.3 | 0.015 ms | 0.006 ms | 2.944 ms | 0.006 ms | 0.052 ms | 100.0% |
| `stress/in_list_100` | 1 | 0.4 | 0.021 ms | 0.010 ms | 0.094 ms | 0.009 ms | 0.071 ms | 100.0% |
| `stress/in_list_1000` | 1 | 4.8 | 0.148 ms | 0.072 ms | 0.760 ms | 0.067 ms | 0.560 ms | 100.0% |
| `stress/in_list_10000` | 1 | 57.5 | 1.468 ms | 0.711 ms | 8.194 ms | 0.680 ms | 5.883 ms | 100.0% |
| `stress/lexical_mix_1000` | 1 | 49.4 | 0.435 ms | 0.246 ms | 1.975 ms | 0.235 ms | 1.527 ms | 100.0% |

## What each row times

- **pgtk-sql**: `Statement::parse`: lex, parse, the arena AST
- **PostgreSQL 18.6**: `raw_parser()` of the pinned release, through pgtk-oracle (no tree comes back)
- **pg_query.rs**: `pg_query::parse`: the raw parser, the protobuf encoding in C and the decoding into Rust structs
- **pg_query.rs (raw parse)**: `pg_query::split_with_parser`: the raw parser alone, no tree comes back
- **sqlparser-rs**: `Parser::parse_sql` with `PostgreSqlDialect`

Each call parses one statement from a `&str` and drops its result. pgtk-sql's time includes its lexer. The PostgreSQL and pg_query rows include the copy into a C string. pg_query runs in a process of its own, because libpg_query and pgtk-oracle compile the same PostgreSQL C symbols; its rounds run after the in-process engines' rounds. The pg_query.rs row is what a user of `pg_query::parse` pays: most of its time is the protobuf encoding and decoding, which the raw-parse row leaves out. `data.json` holds every round.

Made by `packages/pgtk-sql-bench` ([README](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-bench)).

