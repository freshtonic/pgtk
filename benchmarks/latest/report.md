# Parser benchmark: pgtk-sql-v0.8.0

- **Run:** 2026-12-28T21:18:50Z, 31 timed rounds after one warm-up round
- **Commit:** [`00e8cf05`](https://github.com/freshtonic/pgtk/commit/00e8cf05158ba283eb5de163edd84b535c332976)
- **Machine:** AMD EPYC 9V45 96-Core Processor, 4 cores, Ubuntu 26.04.1 LTS
- **Runner:** GitHub Actions runner GitHub Actions 1000014745 (Linux/X64, image ubuntu26 20261214.36.1) ([run](https://github.com/freshtonic/pgtk/actions/runs/52386584556))
- **Rust:** `rustc 1.99.0 (b940084d7 2026-09-28)`
- **Versions:** pgtk-sql 0.8.0 (target version pg18), PostgreSQL 18.6 (pgtk-oracle), pg_query 18.1.0 (libpg_query of PostgreSQL 18.6), sqlparser 0.64.0
- **Corpus:** the frozen PostgreSQL 17.9 regression corpus (`src/test/regress/sql`), one statement per call: 43,474 items, of which PostgreSQL accepts **43,122** (3.56 MiB). This is the full corpus.

Shared runners are noisy. Compare the engines of this run with each other, not the absolute numbers of two runs. Each round is one pass over every corpus file with every engine, in an order that rotates from round to round; a row gives the median round and the spread of the rounds.

## Full corpus

pgtk-sql, PostgreSQL and pg_query parse **all 43,122 statements** that PostgreSQL accepts. Before it times anything, the bench checks that they accept exactly the same statements as PostgreSQL. sqlparser accepts only a part of the corpus, so its row is timed on its own accepted subset and does not compare with the others: the chart hatches its bar, and its relative time is left out.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 100% | 83.77 ms | 83.26–84.19 ms (±0.6%) | 82.32–85.81 ms | 42.5 MiB/s | 1.00× |
| PostgreSQL 18.6 | 100% | 51.27 ms | 51.07–51.49 ms (±0.4%) | 50.69–59.70 ms | 69.5 MiB/s | 0.61× |
| pg_query.rs | 100% | 249.53 ms | 248.23–250.70 ms (±0.5%) | 242.88–267.02 ms | 14.3 MiB/s | 2.98× |
| pg_query.rs (raw parse) | 100% | 45.25 ms | 44.86–45.77 ms (±1.0%) | 44.29–61.04 ms | 78.7 MiB/s | 0.54× |
| sqlparser-rs (partial) | 91.8% (39,587 of 43,122) | 160.81 ms | 160.14–161.36 ms (±0.4%) | 159.38–173.93 ms | 20.1 MiB/s | n/a (own subset) |

![Throughput on the full corpus](full-corpus.svg)

## Head to head

All engines on the statements that every engine accepts, sqlparser among them: 39,587 of 43,122 statements (91.8%). This is the like-for-like comparison with sqlparser.

| Engine | Coverage | Median time | Spread (p25–p75) | Min–max | Throughput | Time vs pgtk-sql |
|---|--:|--:|--:|--:|--:|--:|
| pgtk-sql | 91.8% (39,587 of 43,122) | 75.74 ms | 75.27–76.33 ms (±0.7%) | 74.25–93.07 ms | 42.7 MiB/s | 1.00× |
| PostgreSQL 18.6 | 91.8% (39,587 of 43,122) | 46.71 ms | 46.33–46.88 ms (±0.6%) | 46.13–48.85 ms | 69.2 MiB/s | 0.62× |
| pg_query.rs | 91.8% (39,587 of 43,122) | 230.61 ms | 229.72–232.00 ms (±0.5%) | 226.72–251.87 ms | 14.0 MiB/s | 3.04× |
| pg_query.rs (raw parse) | 91.8% (39,587 of 43,122) | 41.40 ms | 41.10–41.68 ms (±0.7%) | 40.58–44.70 ms | 78.1 MiB/s | 0.55× |
| sqlparser-rs | 91.8% (39,587 of 43,122) | 160.81 ms | 160.14–161.36 ms (±0.4%) | 159.38–173.93 ms | 20.1 MiB/s | 2.12× |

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
| `corpus/advisory_lock` | 22 | 2.2 | 0.109 ms | 0.075 ms | 0.206 ms | 0.034 ms | 0.242 ms | 100.0% |
| `corpus/aggregates` | 512 | 48.1 | 1.938 ms | 0.976 ms | 4.758 ms | 0.787 ms | 3.650 ms | 99.0% |
| `corpus/alter_generic` | 331 | 26.9 | 0.623 ms | 0.358 ms | 1.432 ms | 0.313 ms | 0.724 ms | 81.9% |
| `corpus/alter_operator` | 65 | 7.4 | 0.186 ms | 0.103 ms | 0.578 ms | 0.093 ms | 0.198 ms | 40.0% |
| `corpus/alter_table` | 1,651 | 110.3 | 2.845 ms | 1.718 ms | 6.873 ms | 1.490 ms | 4.363 ms | 93.4% |
| `corpus/amutils` | 10 | 4.1 | 0.099 ms | 0.050 ms | 0.285 ms | 0.048 ms | 0.229 ms | 100.0% |
| `corpus/arrays` | 483 | 29.4 | 1.078 ms | 0.598 ms | 3.224 ms | 0.522 ms | 2.071 ms | 90.1% |
| `corpus/async` | 11 | 0.7 | 0.014 ms | 0.010 ms | 0.036 ms | 0.009 ms | 0.030 ms | 100.0% |
| `corpus/bit` | 132 | 8.0 | 0.225 ms | 0.144 ms | 0.752 ms | 0.124 ms | 0.502 ms | 99.2% |
| `corpus/bitmapops` | 10 | 0.8 | 0.021 ms | 0.013 ms | 0.058 ms | 0.012 ms | 0.040 ms | 100.0% |
| `corpus/boolean` | 98 | 5.3 | 0.152 ms | 0.100 ms | 0.498 ms | 0.086 ms | 0.302 ms | 100.0% |
| `corpus/box` | 101 | 7.7 | 0.215 ms | 0.125 ms | 0.716 ms | 0.111 ms | 0.473 ms | 100.0% |
| `corpus/brin` | 66 | 10.9 | 0.252 ms | 0.145 ms | 0.768 ms | 0.134 ms | 0.531 ms | 93.9% |
| `corpus/brin_bloom` | 38 | 8.9 | 0.148 ms | 0.092 ms | 0.542 ms | 0.086 ms | 0.347 ms | 84.2% |
| `corpus/brin_multi` | 170 | 19.5 | 0.378 ms | 0.242 ms | 1.299 ms | 0.214 ms | 0.870 ms | 97.1% |
| `corpus/btree_index` | 92 | 8.9 | 0.190 ms | 0.116 ms | 0.542 ms | 0.104 ms | 0.362 ms | 94.6% |
| `corpus/case` | 64 | 6.1 | 0.171 ms | 0.095 ms | 0.472 ms | 0.086 ms | 0.341 ms | 100.0% |
| `corpus/char` | 32 | 1.7 | 0.047 ms | 0.031 ms | 0.145 ms | 0.026 ms | 0.089 ms | 100.0% |
| `corpus/circle` | 22 | 1.2 | 0.038 ms | 0.023 ms | 0.108 ms | 0.021 ms | 0.079 ms | 100.0% |
| `corpus/cluster` | 204 | 12.1 | 0.355 ms | 0.217 ms | 1.005 ms | 0.189 ms | 0.656 ms | 88.2% |
| `corpus/collate` | 143 | 10.6 | 0.329 ms | 0.188 ms | 0.977 ms | 0.168 ms | 0.648 ms | 97.2% |
| `corpus/combocid` | 62 | 2.6 | 0.077 ms | 0.053 ms | 0.227 ms | 0.044 ms | 0.150 ms | 100.0% |
| `corpus/comments` | 6 | 1.0 | 0.011 ms | 0.009 ms | 0.019 ms | 0.007 ms | 0.018 ms | 100.0% |
| `corpus/compression` | 87 | 4.9 | 0.147 ms | 0.092 ms | 0.368 ms | 0.079 ms | 0.226 ms | 77.0% |
| `corpus/constraints` | 315 | 18.0 | 0.492 ms | 0.311 ms | 1.282 ms | 0.266 ms | 0.844 ms | 93.0% |
| `corpus/conversion` | 63 | 12.6 | 0.220 ms | 0.132 ms | 0.675 ms | 0.121 ms | 0.302 ms | 38.1% |
| `corpus/copy` | 77 | 6.7 | 0.157 ms | 0.095 ms | 0.362 ms | 0.085 ms | 0.211 ms | 81.8% |
| `corpus/copy2` | 198 | 8.7 | 0.240 ms | 0.161 ms | 0.611 ms | 0.137 ms | 0.306 ms | 86.4% |
| `corpus/copydml` | 59 | 3.6 | 0.091 ms | 0.054 ms | 0.196 ms | 0.046 ms | 0.158 ms | 100.0% |
| `corpus/copyselect` | 31 | 1.6 | 0.052 ms | 0.031 ms | 0.142 ms | 0.027 ms | 0.094 ms | 100.0% |
| `corpus/create_aggregate` | 59 | 8.0 | 0.218 ms | 0.103 ms | 0.516 ms | 0.096 ms | 0.190 ms | 71.2% |
| `corpus/create_am` | 138 | 13.7 | 0.338 ms | 0.193 ms | 0.892 ms | 0.173 ms | 0.511 ms | 70.3% |
| `corpus/create_cast` | 24 | 2.2 | 0.056 ms | 0.033 ms | 0.154 ms | 0.030 ms | 0.076 ms | 70.8% |
| `corpus/create_function_c` | 2 | 0.3 | 0.005 ms | 0.003 ms | 0.014 ms | 0.003 ms | 0.007 ms | 100.0% |
| `corpus/create_function_sql` | 148 | 12.1 | 0.295 ms | 0.179 ms | 0.918 ms | 0.157 ms | 0.510 ms | 95.9% |
| `corpus/create_index` | 606 | 46.3 | 1.092 ms | 0.689 ms | 3.226 ms | 0.599 ms | 2.087 ms | 86.0% |
| `corpus/create_index_spgist` | 202 | 16.3 | 0.388 ms | 0.237 ms | 1.361 ms | 0.203 ms | 0.960 ms | 100.0% |
| `corpus/create_misc` | 88 | 5.6 | 0.179 ms | 0.097 ms | 0.483 ms | 0.084 ms | 0.302 ms | 89.8% |
| `corpus/create_operator` | 88 | 6.4 | 0.154 ms | 0.093 ms | 0.376 ms | 0.082 ms | 0.124 ms | 71.6% |
| `corpus/create_procedure` | 107 | 5.3 | 0.166 ms | 0.104 ms | 0.470 ms | 0.089 ms | 0.171 ms | 73.8% |
| `corpus/create_role` | 137 | 8.5 | 0.146 ms | 0.114 ms | 0.338 ms | 0.097 ms | 0.196 ms | 97.8% |
| `corpus/create_schema` | 27 | 2.8 | 0.050 ms | 0.031 ms | 0.090 ms | 0.028 ms | 0.010 ms | 33.3% |
| `corpus/create_table` | 323 | 27.6 | 0.618 ms | 0.377 ms | 1.461 ms | 0.336 ms | 1.175 ms | 96.0% |
| `corpus/create_table_like` | 144 | 8.5 | 0.250 ms | 0.150 ms | 0.635 ms | 0.132 ms | 0.317 ms | 75.0% |
| `corpus/create_type` | 80 | 7.3 | 0.170 ms | 0.102 ms | 0.462 ms | 0.092 ms | 0.235 ms | 90.0% |
| `corpus/create_view` | 305 | 24.5 | 0.792 ms | 0.434 ms | 2.271 ms | 0.394 ms | 1.368 ms | 97.4% |
| `corpus/database` | 16 | 0.9 | 0.030 ms | 0.018 ms | 0.055 ms | 0.015 ms | 0.019 ms | 50.0% |
| `corpus/date` | 270 | 11.3 | 0.268 ms | 0.205 ms | 1.073 ms | 0.170 ms | 0.628 ms | 100.0% |
| `corpus/dbsize` | 25 | 3.0 | 0.070 ms | 0.043 ms | 0.257 ms | 0.039 ms | 0.166 ms | 100.0% |
| `corpus/delete` | 10 | 0.6 | 0.023 ms | 0.013 ms | 0.058 ms | 0.012 ms | 0.041 ms | 100.0% |
| `corpus/dependency` | 62 | 3.3 | 0.093 ms | 0.058 ms | 0.193 ms | 0.049 ms | 0.100 ms | 82.3% |
| `corpus/domain` | 461 | 24.6 | 0.731 ms | 0.455 ms | 1.989 ms | 0.393 ms | 0.986 ms | 76.8% |
| `corpus/drop_if_exists` | 161 | 8.4 | 0.202 ms | 0.136 ms | 0.494 ms | 0.116 ms | 0.172 ms | 67.7% |
| `corpus/drop_operator` | 12 | 1.3 | 0.039 ms | 0.020 ms | 0.120 ms | 0.019 ms | 0.050 ms | 50.0% |
| `corpus/encoding` | 59 | 7.8 | 0.140 ms | 0.092 ms | 0.432 ms | 0.083 ms | 0.364 ms | 98.3% |
| `corpus/enum` | 170 | 9.2 | 0.228 ms | 0.151 ms | 0.643 ms | 0.128 ms | 0.425 ms | 100.0% |
| `corpus/equivclass` | 79 | 8.0 | 0.226 ms | 0.121 ms | 0.700 ms | 0.111 ms | 0.440 ms | 94.9% |
| `corpus/errors` | 44 | 2.7 | 0.069 ms | 0.043 ms | 0.172 ms | 0.038 ms | 0.100 ms | 90.9% |
| `corpus/euc_kr` | 1 | 0.1 | 0.004 ms | 0.002 ms | 0.010 ms | 0.002 ms | 0.010 ms | 100.0% |
| `corpus/event_trigger` | 229 | 21.1 | 0.393 ms | 0.251 ms | 0.863 ms | 0.222 ms | 0.402 ms | 62.4% |
| `corpus/event_trigger_login` | 10 | 0.6 | 0.015 ms | 0.009 ms | 0.032 ms | 0.008 ms | 0.017 ms | 70.0% |
| `corpus/explain` | 50 | 5.2 | 0.067 ms | 0.056 ms | 0.193 ms | 0.051 ms | 0.155 ms | 100.0% |
| `corpus/expressions` | 71 | 6.1 | 0.185 ms | 0.105 ms | 0.566 ms | 0.094 ms | 0.358 ms | 97.2% |
| `corpus/fast_default` | 269 | 17.3 | 0.505 ms | 0.300 ms | 1.396 ms | 0.264 ms | 0.901 ms | 98.1% |
| `corpus/float4` | 100 | 11.2 | 0.220 ms | 0.131 ms | 0.759 ms | 0.118 ms | 0.512 ms | 96.0% |
| `corpus/float8` | 169 | 15.9 | 0.357 ms | 0.213 ms | 1.244 ms | 0.188 ms | 0.839 ms | 97.6% |
| `corpus/foreign_data` | 526 | 32.2 | 0.775 ms | 0.474 ms | 1.706 ms | 0.414 ms | 0.936 ms | 71.5% |
| `corpus/foreign_key` | 1,151 | 79.3 | 1.847 ms | 1.164 ms | 4.944 ms | 1.028 ms | 3.295 ms | 96.9% |
| `corpus/functional_deps` | 40 | 5.1 | 0.156 ms | 0.081 ms | 0.458 ms | 0.077 ms | 0.315 ms | 100.0% |
| `corpus/generated` | 118 | 7.3 | 0.239 ms | 0.134 ms | 0.665 ms | 0.120 ms | 0.434 ms | 98.3% |
| `corpus/geometry` | 162 | 14.2 | 0.477 ms | 0.253 ms | 1.566 ms | 0.234 ms | 1.082 ms | 100.0% |
| `corpus/gin` | 59 | 5.3 | 0.146 ms | 0.085 ms | 0.422 ms | 0.078 ms | 0.279 ms | 98.3% |
| `corpus/gist` | 62 | 6.1 | 0.185 ms | 0.104 ms | 0.561 ms | 0.096 ms | 0.460 ms | 93.5% |
| `corpus/groupingsets` | 171 | 20.1 | 0.776 ms | 0.379 ms | 2.380 ms | 0.351 ms | 1.611 ms | 93.6% |
| `corpus/guc` | 214 | 9.5 | 0.215 ms | 0.166 ms | 0.592 ms | 0.142 ms | 0.416 ms | 100.0% |
| `corpus/hash_func` | 41 | 12.0 | 0.321 ms | 0.166 ms | 1.226 ms | 0.155 ms | 0.773 ms | 100.0% |
| `corpus/hash_index` | 96 | 7.7 | 0.170 ms | 0.107 ms | 0.461 ms | 0.096 ms | 0.308 ms | 91.7% |
| `corpus/hash_part` | 28 | 2.8 | 0.069 ms | 0.040 ms | 0.190 ms | 0.037 ms | 0.108 ms | 75.0% |
| `corpus/horology` | 330 | 23.5 | 0.469 ms | 0.331 ms | 1.682 ms | 0.283 ms | 1.040 ms | 98.2% |
| `corpus/identity` | 270 | 19.0 | 0.487 ms | 0.284 ms | 1.204 ms | 0.253 ms | 0.768 ms | 89.6% |
| `corpus/incremental_sort` | 119 | 12.4 | 0.289 ms | 0.169 ms | 0.932 ms | 0.152 ms | 0.626 ms | 100.0% |
| `corpus/index_including` | 135 | 10.1 | 0.322 ms | 0.179 ms | 0.993 ms | 0.162 ms | 0.628 ms | 96.3% |
| `corpus/index_including_gist` | 50 | 3.6 | 0.126 ms | 0.070 ms | 0.445 ms | 0.064 ms | 0.286 ms | 98.0% |
| `corpus/indexing` | 560 | 43.6 | 1.021 ms | 0.623 ms | 2.841 ms | 0.548 ms | 2.002 ms | 92.1% |
| `corpus/indirect_toast` | 27 | 2.7 | 0.073 ms | 0.042 ms | 0.208 ms | 0.039 ms | 0.136 ms | 92.6% |
| `corpus/inet` | 109 | 6.8 | 0.198 ms | 0.122 ms | 0.699 ms | 0.107 ms | 0.446 ms | 100.0% |
| `corpus/infinite_recurse` | 2 | 0.6 | 0.005 ms | 0.004 ms | 0.011 ms | 0.004 ms | 0.008 ms | 100.0% |
| `corpus/inherit` | 677 | 46.3 | 1.338 ms | 0.782 ms | 3.939 ms | 0.687 ms | 2.687 ms | 99.6% |
| `corpus/init_privs` | 4 | 0.3 | 0.008 ms | 0.005 ms | 0.018 ms | 0.004 ms | 0.011 ms | 100.0% |
| `corpus/insert` | 387 | 27.4 | 0.715 ms | 0.425 ms | 1.858 ms | 0.374 ms | 1.188 ms | 91.5% |
| `corpus/insert_conflict` | 257 | 27.8 | 0.587 ms | 0.344 ms | 1.527 ms | 0.309 ms | 0.975 ms | 89.5% |
| `corpus/int2` | 76 | 3.6 | 0.127 ms | 0.077 ms | 0.449 ms | 0.067 ms | 0.254 ms | 100.0% |
| `corpus/int4` | 94 | 5.2 | 0.176 ms | 0.104 ms | 0.646 ms | 0.091 ms | 0.382 ms | 100.0% |
| `corpus/int8` | 167 | 10.0 | 0.293 ms | 0.179 ms | 1.063 ms | 0.156 ms | 0.656 ms | 100.0% |
| `corpus/interval` | 442 | 29.8 | 0.564 ms | 0.428 ms | 2.239 ms | 0.368 ms | 1.367 ms | 100.0% |
| `corpus/join` | 722 | 84.3 | 2.789 ms | 1.384 ms | 8.373 ms | 1.273 ms | 5.992 ms | 99.6% |
| `corpus/join_hash` | 279 | 22.0 | 0.457 ms | 0.290 ms | 1.364 ms | 0.255 ms | 0.979 ms | 100.0% |
| `corpus/json` | 406 | 29.1 | 0.698 ms | 0.453 ms | 2.543 ms | 0.398 ms | 1.611 ms | 95.1% |
| `corpus/json_encoding` | 43 | 3.2 | 0.049 ms | 0.040 ms | 0.190 ms | 0.035 ms | 0.103 ms | 100.0% |
| `corpus/jsonb` | 855 | 54.3 | 1.277 ms | 0.843 ms | 4.490 ms | 0.719 ms | 2.822 ms | 93.2% |
| `corpus/jsonb_jsonpath` | 766 | 58.2 | 0.859 ms | 0.679 ms | 3.185 ms | 0.575 ms | 2.674 ms | 100.0% |
| `corpus/jsonpath` | 224 | 8.1 | 0.176 ms | 0.154 ms | 0.695 ms | 0.121 ms | 0.418 ms | 100.0% |
| `corpus/jsonpath_encoding` | 31 | 2.1 | 0.030 ms | 0.025 ms | 0.101 ms | 0.022 ms | 0.067 ms | 100.0% |
| `corpus/largeobject` | 109 | 6.7 | 0.138 ms | 0.097 ms | 0.417 ms | 0.082 ms | 0.315 ms | 96.3% |
| `corpus/limit` | 78 | 5.5 | 0.172 ms | 0.098 ms | 0.485 ms | 0.087 ms | 0.339 ms | 97.4% |
| `corpus/line` | 35 | 1.8 | 0.043 ms | 0.030 ms | 0.140 ms | 0.027 ms | 0.097 ms | 100.0% |
| `corpus/lock` | 130 | 6.0 | 0.137 ms | 0.102 ms | 0.380 ms | 0.085 ms | 0.232 ms | 100.0% |
| `corpus/lseg` | 16 | 0.8 | 0.019 ms | 0.014 ms | 0.057 ms | 0.012 ms | 0.043 ms | 100.0% |
| `corpus/macaddr` | 30 | 1.8 | 0.043 ms | 0.029 ms | 0.139 ms | 0.025 ms | 0.097 ms | 100.0% |
| `corpus/macaddr8` | 63 | 3.8 | 0.073 ms | 0.053 ms | 0.264 ms | 0.045 ms | 0.173 ms | 100.0% |
| `corpus/maintain_every` | 16 | 0.9 | 0.021 ms | 0.015 ms | 0.049 ms | 0.013 ms | 0.033 ms | 100.0% |
| `corpus/matview` | 179 | 12.2 | 0.306 ms | 0.193 ms | 0.808 ms | 0.170 ms | 0.456 ms | 89.4% |
| `corpus/md5` | 14 | 1.3 | 0.023 ms | 0.015 ms | 0.077 ms | 0.013 ms | 0.054 ms | 100.0% |
| `corpus/memoize` | 69 | 6.7 | 0.142 ms | 0.088 ms | 0.384 ms | 0.081 ms | 0.281 ms | 98.6% |
| `corpus/merge` | 563 | 48.2 | 1.212 ms | 0.700 ms | 3.418 ms | 0.628 ms | 2.192 ms | 96.8% |
| `corpus/misc` | 55 | 5.9 | 0.141 ms | 0.083 ms | 0.413 ms | 0.075 ms | 0.288 ms | 98.2% |
| `corpus/misc_functions` | 112 | 8.2 | 0.210 ms | 0.132 ms | 0.655 ms | 0.117 ms | 0.418 ms | 89.3% |
| `corpus/misc_sanity` | 5 | 1.8 | 0.034 ms | 0.019 ms | 0.113 ms | 0.018 ms | 0.073 ms | 100.0% |
| `corpus/money` | 109 | 4.2 | 0.128 ms | 0.090 ms | 0.462 ms | 0.075 ms | 0.277 ms | 100.0% |
| `corpus/multirangetypes` | 605 | 40.8 | 1.128 ms | 0.709 ms | 3.942 ms | 0.620 ms | 3.002 ms | 99.0% |
| `corpus/mvcc` | 9 | 1.2 | 0.014 ms | 0.011 ms | 0.030 ms | 0.010 ms | 0.019 ms | 88.9% |
| `corpus/name` | 40 | 3.1 | 0.065 ms | 0.044 ms | 0.205 ms | 0.039 ms | 0.146 ms | 97.5% |
| `corpus/namespace` | 41 | 2.7 | 0.072 ms | 0.045 ms | 0.172 ms | 0.040 ms | 0.092 ms | 87.8% |
| `corpus/numeric` | 1,018 | 59.8 | 1.463 ms | 0.969 ms | 5.008 ms | 0.822 ms | 3.594 ms | 99.2% |
| `corpus/numeric_big` | 552 | 297.2 | 1.003 ms | 1.082 ms | 3.730 ms | 0.997 ms | 2.990 ms | 98.6% |
| `corpus/numerology` | 62 | 3.0 | 0.093 ms | 0.068 ms | 0.278 ms | 0.058 ms | 0.202 ms | 98.4% |
| `corpus/object_address` | 81 | 13.0 | 0.254 ms | 0.150 ms | 0.698 ms | 0.137 ms | 0.369 ms | 82.7% |
| `corpus/oid` | 37 | 1.7 | 0.050 ms | 0.033 ms | 0.164 ms | 0.028 ms | 0.111 ms | 100.0% |
| `corpus/oidjoins` | 1 | 1.5 | 0.002 ms | 0.004 ms | 0.007 ms | 0.004 ms |  | 0.0% |
| `corpus/opr_sanity` | 130 | 52.1 | 1.046 ms | 0.549 ms | 3.894 ms | 0.531 ms | 2.632 ms | 100.0% |
| `corpus/partition_aggregate` | 135 | 16.7 | 0.474 ms | 0.247 ms | 1.555 ms | 0.228 ms | 1.114 ms | 100.0% |
| `corpus/partition_info` | 73 | 5.3 | 0.118 ms | 0.078 ms | 0.391 ms | 0.068 ms | 0.246 ms | 87.7% |
| `corpus/partition_join` | 600 | 64.2 | 2.146 ms | 1.074 ms | 7.393 ms | 0.992 ms | 5.008 ms | 99.7% |
| `corpus/partition_prune` | 697 | 55.4 | 1.451 ms | 0.851 ms | 4.407 ms | 0.755 ms | 3.124 ms | 98.4% |
| `corpus/password` | 45 | 3.5 | 0.055 ms | 0.042 ms | 0.151 ms | 0.038 ms | 0.104 ms | 100.0% |
| `corpus/path` | 23 | 1.2 | 0.030 ms | 0.021 ms | 0.089 ms | 0.018 ms | 0.065 ms | 100.0% |
| `corpus/pg_lsn` | 31 | 1.8 | 0.056 ms | 0.035 ms | 0.203 ms | 0.031 ms | 0.117 ms | 100.0% |
| `corpus/plancache` | 97 | 5.5 | 0.131 ms | 0.090 ms | 0.352 ms | 0.079 ms | 0.237 ms | 97.9% |
| `corpus/plpgsql` | 941 | 117.9 | 1.495 ms | 1.066 ms | 4.459 ms | 0.936 ms | 2.731 ms | 93.9% |
| `corpus/point` | 43 | 3.1 | 0.096 ms | 0.056 ms | 0.297 ms | 0.051 ms | 0.194 ms | 100.0% |
| `corpus/polygon` | 62 | 5.3 | 0.122 ms | 0.075 ms | 0.412 ms | 0.067 ms | 0.273 ms | 100.0% |
| `corpus/polymorphism` | 423 | 36.8 | 0.947 ms | 0.542 ms | 3.030 ms | 0.486 ms | 1.778 ms | 95.7% |
| `corpus/portals` | 349 | 13.6 | 0.354 ms | 0.261 ms | 0.961 ms | 0.214 ms | 0.554 ms | 87.1% |
| `corpus/portals_p2` | 41 | 1.2 | 0.028 ms | 0.025 ms | 0.101 ms | 0.020 ms | 0.063 ms | 100.0% |
| `corpus/predicate` | 42 | 5.3 | 0.109 ms | 0.061 ms | 0.324 ms | 0.055 ms | 0.218 ms | 100.0% |
| `corpus/prepare` | 33 | 2.2 | 0.067 ms | 0.041 ms | 0.200 ms | 0.036 ms | 0.119 ms | 93.9% |
| `corpus/prepared_xacts` | 83 | 3.8 | 0.080 ms | 0.064 ms | 0.254 ms | 0.055 ms | 0.147 ms | 81.9% |
| `corpus/privileges` | 1,216 | 70.3 | 1.726 ms | 1.125 ms | 4.727 ms | 0.969 ms | 2.995 ms | 92.4% |
| `corpus/psql` | 164 | 4.0 | 0.121 ms | 0.101 ms | 0.328 ms | 0.080 ms | 0.197 ms | 96.3% |
| `corpus/psql_crosstab` | 8 | 0.8 | 0.028 ms | 0.016 ms | 0.075 ms | 0.014 ms | 0.029 ms | 87.5% |
| `corpus/publication` | 646 | 45.8 | 0.841 ms | 0.589 ms | 1.975 ms | 0.511 ms | 0.763 ms | 56.8% |
| `corpus/random` | 48 | 9.0 | 0.165 ms | 0.095 ms | 0.514 ms | 0.088 ms | 0.387 ms | 100.0% |
| `corpus/rangefuncs` | 428 | 32.6 | 0.966 ms | 0.545 ms | 3.069 ms | 0.481 ms | 1.610 ms | 93.5% |
| `corpus/rangetypes` | 407 | 26.9 | 0.756 ms | 0.469 ms | 2.461 ms | 0.410 ms | 1.829 ms | 99.8% |
| `corpus/regex` | 105 | 5.7 | 0.116 ms | 0.093 ms | 0.436 ms | 0.079 ms | 0.321 ms | 100.0% |
| `corpus/regproc` | 105 | 4.7 | 0.107 ms | 0.083 ms | 0.397 ms | 0.069 ms | 0.298 ms | 100.0% |
| `corpus/reindex_catalog` | 20 | 1.4 | 0.013 ms | 0.014 ms | 0.031 ms | 0.012 ms | 0.003 ms | 15.0% |
| `corpus/reloptions` | 62 | 5.3 | 0.120 ms | 0.073 ms | 0.325 ms | 0.066 ms | 0.222 ms | 91.9% |
| `corpus/replica_identity` | 56 | 5.3 | 0.091 ms | 0.061 ms | 0.239 ms | 0.054 ms | 0.172 ms | 98.2% |
| `corpus/returning` | 77 | 4.5 | 0.174 ms | 0.096 ms | 0.500 ms | 0.087 ms | 0.312 ms | 100.0% |
| `corpus/roleattributes` | 80 | 8.8 | 0.142 ms | 0.105 ms | 0.655 ms | 0.092 ms | 0.366 ms | 98.8% |
| `corpus/rowsecurity` | 773 | 55.9 | 1.292 ms | 0.812 ms | 3.797 ms | 0.711 ms | 2.599 ms | 99.1% |
| `corpus/rowtypes` | 237 | 17.8 | 0.593 ms | 0.329 ms | 1.745 ms | 0.297 ms | 1.183 ms | 86.5% |
| `corpus/rules` | 618 | 42.0 | 1.125 ms | 0.684 ms | 3.148 ms | 0.593 ms | 2.162 ms | 97.7% |
| `corpus/sanity_check` | 3 | 0.8 | 0.022 ms | 0.012 ms | 0.071 ms | 0.011 ms | 0.050 ms | 100.0% |
| `corpus/security_label` | 28 | 1.4 | 0.035 ms | 0.023 ms | 0.076 ms | 0.020 ms | 0.030 ms | 67.9% |
| `corpus/select` | 87 | 7.7 | 0.204 ms | 0.117 ms | 0.629 ms | 0.106 ms | 0.426 ms | 100.0% |
| `corpus/select_distinct` | 76 | 5.5 | 0.123 ms | 0.082 ms | 0.380 ms | 0.073 ms | 0.267 ms | 100.0% |
| `corpus/select_distinct_on` | 8 | 1.3 | 0.029 ms | 0.016 ms | 0.093 ms | 0.015 ms | 0.066 ms | 100.0% |
| `corpus/select_having` | 23 | 1.6 | 0.052 ms | 0.031 ms | 0.175 ms | 0.027 ms | 0.122 ms | 100.0% |
| `corpus/select_implicit` | 44 | 5.1 | 0.105 ms | 0.062 ms | 0.347 ms | 0.056 ms | 0.253 ms | 100.0% |
| `corpus/select_into` | 67 | 4.7 | 0.125 ms | 0.075 ms | 0.314 ms | 0.067 ms | 0.145 ms | 74.6% |
| `corpus/select_parallel` | 235 | 17.0 | 0.471 ms | 0.277 ms | 1.324 ms | 0.250 ms | 0.911 ms | 99.6% |
| `corpus/select_views` | 52 | 5.1 | 0.112 ms | 0.067 ms | 0.330 ms | 0.060 ms | 0.231 ms | 98.1% |
| `corpus/sequence` | 260 | 11.5 | 0.287 ms | 0.207 ms | 0.831 ms | 0.173 ms | 0.493 ms | 86.5% |
| `corpus/spgist` | 31 | 3.4 | 0.094 ms | 0.054 ms | 0.263 ms | 0.050 ms | 0.185 ms | 93.5% |
| `corpus/sqljson` | 214 | 17.6 | 0.558 ms | 0.311 ms | 1.563 ms | 0.279 ms | 0.665 ms | 57.9% |
| `corpus/sqljson_jsontable` | 113 | 17.2 | 0.452 ms | 0.237 ms | 1.201 ms | 0.217 ms | 0.200 ms | 46.0% |
| `corpus/sqljson_queryfuncs` | 299 | 24.7 | 0.598 ms | 0.371 ms | 1.799 ms | 0.327 ms | 0.437 ms | 39.1% |
| `corpus/stats` | 318 | 19.1 | 0.380 ms | 0.284 ms | 1.110 ms | 0.241 ms | 0.742 ms | 97.2% |
| `corpus/stats_ext` | 811 | 76.8 | 1.305 ms | 0.876 ms | 4.596 ms | 0.767 ms | 2.242 ms | 82.2% |
| `corpus/strings` | 437 | 28.1 | 0.707 ms | 0.461 ms | 2.236 ms | 0.395 ms | 1.687 ms | 94.5% |
| `corpus/subscription` | 155 | 12.5 | 0.191 ms | 0.136 ms | 0.421 ms | 0.116 ms | 0.085 ms | 33.5% |
| `corpus/subselect` | 269 | 30.2 | 0.954 ms | 0.491 ms | 2.750 ms | 0.453 ms | 1.980 ms | 98.5% |
| `corpus/sysviews` | 27 | 3.4 | 0.065 ms | 0.041 ms | 0.189 ms | 0.038 ms | 0.139 ms | 100.0% |
| `corpus/tablesample` | 55 | 3.9 | 0.111 ms | 0.064 ms | 0.298 ms | 0.057 ms | 0.209 ms | 96.4% |
| `corpus/tablespace` | 200 | 17.0 | 0.364 ms | 0.226 ms | 0.849 ms | 0.203 ms | 0.483 ms | 64.0% |
| `corpus/temp` | 161 | 7.8 | 0.172 ms | 0.128 ms | 0.463 ms | 0.108 ms | 0.294 ms | 91.3% |
| `corpus/test_setup` | 60 | 5.0 | 0.134 ms | 0.078 ms | 0.331 ms | 0.070 ms | 0.177 ms | 76.7% |
| `corpus/text` | 73 | 3.9 | 0.124 ms | 0.079 ms | 0.379 ms | 0.069 ms | 0.258 ms | 80.8% |
| `corpus/tid` | 41 | 2.1 | 0.059 ms | 0.040 ms | 0.180 ms | 0.036 ms | 0.118 ms | 100.0% |
| `corpus/tidrangescan` | 45 | 3.1 | 0.091 ms | 0.054 ms | 0.297 ms | 0.048 ms | 0.188 ms | 88.9% |
| `corpus/tidscan` | 49 | 3.5 | 0.109 ms | 0.061 ms | 0.350 ms | 0.055 ms | 0.196 ms | 93.9% |
| `corpus/time` | 44 | 2.9 | 0.055 ms | 0.042 ms | 0.200 ms | 0.036 ms | 0.129 ms | 100.0% |
| `corpus/timestamp` | 169 | 15.4 | 0.281 ms | 0.193 ms | 0.989 ms | 0.170 ms | 0.692 ms | 100.0% |
| `corpus/timestamptz` | 361 | 26.9 | 0.471 ms | 0.342 ms | 1.701 ms | 0.292 ms | 1.144 ms | 98.3% |
| `corpus/timetz` | 57 | 4.3 | 0.076 ms | 0.055 ms | 0.267 ms | 0.048 ms | 0.166 ms | 96.5% |
| `corpus/transactions` | 433 | 15.6 | 0.329 ms | 0.284 ms | 0.991 ms | 0.231 ms | 0.578 ms | 96.1% |
| `corpus/triggers` | 1,043 | 94.9 | 1.811 ms | 1.157 ms | 4.566 ms | 1.022 ms | 3.107 ms | 94.2% |
| `corpus/truncate` | 193 | 9.3 | 0.234 ms | 0.161 ms | 0.638 ms | 0.135 ms | 0.406 ms | 98.4% |
| `corpus/tsdicts` | 126 | 9.6 | 0.181 ms | 0.123 ms | 0.522 ms | 0.105 ms | 0.391 ms | 88.1% |
| `corpus/tsearch` | 408 | 33.9 | 0.634 ms | 0.430 ms | 2.177 ms | 0.370 ms | 1.629 ms | 96.6% |
| `corpus/tsrf` | 74 | 7.6 | 0.251 ms | 0.131 ms | 0.733 ms | 0.121 ms | 0.568 ms | 98.6% |
| `corpus/tstypes` | 223 | 12.8 | 0.298 ms | 0.206 ms | 1.056 ms | 0.175 ms | 0.725 ms | 100.0% |
| `corpus/tuplesort` | 103 | 9.8 | 0.196 ms | 0.128 ms | 0.603 ms | 0.115 ms | 0.434 ms | 84.5% |
| `corpus/txid` | 34 | 2.3 | 0.046 ms | 0.034 ms | 0.143 ms | 0.029 ms | 0.099 ms | 100.0% |
| `corpus/type_sanity` | 60 | 17.1 | 0.422 ms | 0.210 ms | 1.505 ms | 0.201 ms | 1.011 ms | 100.0% |
| `corpus/typed_table` | 28 | 1.6 | 0.060 ms | 0.035 ms | 0.133 ms | 0.032 ms | 0.044 ms | 60.7% |
| `corpus/unicode` | 16 | 1.2 | 0.041 ms | 0.024 ms | 0.116 ms | 0.021 ms | 0.082 ms | 100.0% |
| `corpus/union` | 191 | 17.6 | 0.572 ms | 0.304 ms | 1.677 ms | 0.279 ms | 1.335 ms | 99.0% |
| `corpus/updatable_views` | 1,100 | 74.5 | 2.128 ms | 1.224 ms | 6.167 ms | 1.068 ms | 4.091 ms | 97.9% |
| `corpus/update` | 257 | 24.2 | 0.564 ms | 0.333 ms | 1.695 ms | 0.298 ms | 1.030 ms | 99.2% |
| `corpus/uuid` | 44 | 3.7 | 0.076 ms | 0.050 ms | 0.220 ms | 0.046 ms | 0.161 ms | 100.0% |
| `corpus/vacuum` | 291 | 14.1 | 0.362 ms | 0.250 ms | 0.972 ms | 0.211 ms | 0.451 ms | 70.1% |
| `corpus/vacuum_parallel` | 14 | 2.1 | 0.031 ms | 0.022 ms | 0.083 ms | 0.020 ms | 0.060 ms | 92.9% |
| `corpus/varchar` | 22 | 1.3 | 0.033 ms | 0.021 ms | 0.102 ms | 0.019 ms | 0.068 ms | 100.0% |
| `corpus/window` | 378 | 68.5 | 1.706 ms | 0.872 ms | 5.189 ms | 0.805 ms | 3.113 ms | 78.8% |
| `corpus/with` | 304 | 43.3 | 1.311 ms | 0.678 ms | 3.884 ms | 0.629 ms | 2.276 ms | 86.2% |
| `corpus/write_parallel` | 22 | 1.4 | 0.040 ms | 0.024 ms | 0.098 ms | 0.021 ms | 0.073 ms | 90.9% |
| `corpus/xid` | 68 | 4.3 | 0.111 ms | 0.075 ms | 0.371 ms | 0.066 ms | 0.232 ms | 100.0% |
| `corpus/xml` | 250 | 28.2 | 0.542 ms | 0.337 ms | 1.479 ms | 0.303 ms | 0.463 ms | 54.8% |
| `corpus/xmlmap` | 40 | 2.9 | 0.085 ms | 0.052 ms | 0.241 ms | 0.046 ms | 0.205 ms | 97.5% |

</details>

## Stress fixtures

One generated statement each (`packages/pgtk-sql/fixtures/stress`), outside the corpus totals above. A blank time means that the engine does not accept the statement.

| Workload | Stmts | KiB | pgtk-sql | PostgreSQL 18.6 | pg_query.rs | pg_query.rs (raw parse) | sqlparser-rs | sqlparser coverage |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| `stress/insert_values_100` | 1 | 2.6 | 0.057 ms | 0.027 ms | 0.218 ms | 0.026 ms | 0.225 ms | 100.0% |
| `stress/insert_values_1000` | 1 | 29.0 | 0.515 ms | 0.249 ms | 2.053 ms | 0.233 ms | 2.027 ms | 100.0% |
| `stress/insert_values_10000` | 1 | 319.0 | 5.092 ms | 2.493 ms | 29.512 ms | 2.354 ms | 19.525 ms | 100.0% |
| `stress/bool_chain_10` | 1 | 0.1 | 0.009 ms | 0.004 ms | 0.054 ms | 0.003 ms | 0.040 ms | 100.0% |
| `stress/bool_chain_100` | 1 | 0.6 | 0.018 ms | 0.010 ms | 2.588 ms | 0.010 ms | 0.087 ms | 100.0% |
| `stress/bool_chain_1000` | 1 | 5.9 | 0.151 ms | 0.085 ms | 1.766 ms | 0.082 ms | 0.659 ms | 100.0% |
| `stress/select_list_100` | 1 | 0.5 | 0.020 ms | 0.011 ms | 0.146 ms | 0.011 ms | 0.070 ms | 100.0% |
| `stress/select_list_1000` | 1 | 5.8 | 0.163 ms | 0.090 ms | 1.451 ms | 0.086 ms | 0.596 ms | 100.0% |
| `stress/select_list_10000` | 1 | 67.3 | 1.666 ms | 0.913 ms | 24.675 ms | 0.874 ms | 5.601 ms | 100.0% |
| `stress/nested_subquery_5` | 1 | 0.1 | 0.008 ms | 0.003 ms | 0.056 ms | 0.002 ms | 0.027 ms | 100.0% |
| `stress/nested_subquery_10` | 1 | 0.2 | 0.008 ms | 0.004 ms | 0.035 ms | 0.003 ms | 0.031 ms | 100.0% |
| `stress/nested_subquery_15` | 1 | 0.3 | 0.011 ms | 0.005 ms | 2.770 ms | 0.004 ms | 0.038 ms | 100.0% |
| `stress/in_list_100` | 1 | 0.4 | 0.015 ms | 0.007 ms | 0.076 ms | 0.007 ms | 0.054 ms | 100.0% |
| `stress/in_list_1000` | 1 | 4.8 | 0.105 ms | 0.052 ms | 0.562 ms | 0.048 ms | 0.387 ms | 100.0% |
| `stress/in_list_10000` | 1 | 57.5 | 1.042 ms | 0.509 ms | 6.038 ms | 0.481 ms | 3.954 ms | 100.0% |
| `stress/lexical_mix_1000` | 1 | 49.4 | 0.347 ms | 0.175 ms | 1.432 ms | 0.164 ms | 1.092 ms | 100.0% |

## What each row times

- **pgtk-sql**: `Statement::parse`: lex, parse, the arena AST
- **PostgreSQL 18.6**: `raw_parser()` of the pinned release, through pgtk-oracle (no tree comes back)
- **pg_query.rs**: `pg_query::parse`: the raw parser, the protobuf encoding in C and the decoding into Rust structs
- **pg_query.rs (raw parse)**: `pg_query::split_with_parser`: the raw parser alone, no tree comes back
- **sqlparser-rs**: `Parser::parse_sql` with `PostgreSqlDialect`

Each call parses one statement from a `&str` and drops its result. pgtk-sql's time includes its lexer. The PostgreSQL and pg_query rows include the copy into a C string. pg_query runs in a process of its own, because libpg_query and pgtk-oracle compile the same PostgreSQL C symbols; its rounds run after the in-process engines' rounds. The pg_query.rs row is what a user of `pg_query::parse` pays: most of its time is the protobuf encoding and decoding, which the raw-parse row leaves out. `data.json` holds every round.

Made by `packages/pgtk-sql-bench` ([README](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-bench)).

