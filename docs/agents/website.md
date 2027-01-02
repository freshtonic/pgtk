# The website

`site/` is the website at <https://pgtk.dev/>. `site/build.py` builds it into
`site/out` and checks every internal link and anchor. It needs Cargo and
[mdBook](https://github.com/rust-lang/mdBook/releases) at the version in `.github/workflows/site.yml`.

- `site/home.html` is the home page. Each file in `site/crates/` is the page of one crate, and
  `site/crate.html` gives all of them the same layout. Change the layout there, never in one crate.
  The badges on a crate's page come from the README of that crate.
- `site/style.css` is the only style sheet of those pages. `site/docs/theme/pgtk.css` applies the same
  colours to the documentation.
- `site/wordmark.svg` is the logo, and `site/wordmark-dark.svg` is the copy that the README shows on a
  dark page. `site/logo.svg` is the page icon. The four dots are two colons, the cast operator `::`. The
  letters are outlines from Outfit, so they need no font. Keep the word PostgreSQL and any elephant out of the logo:
  [PostgreSQL's trademark policy](https://www.postgresql.org/about/policies/trademarks/) covers both.
- `site/logos/` has the logo of each published crate, and a `-dark` copy for a dark page. The name of the
  crate follows `pgtk` in bold letters. The README of the crate shows both, and the page of the crate
  shows the first. A new published crate needs both files.
- `site/docs` is an mdBook. Give each topic its own page, and add it to `site/docs/src/SUMMARY.md`.
- `/pgtk-sql/grammar/` is the output of `cargo xtask railroad`, which `site/build.py` runs for the version in
  `GRAMMAR_VERSION`. The build adds the site's menu to each page, and `site/grammar.css` is the style of that
  menu. Change the pages in `packages/pgtk-sql-xtask`. When you change `GRAMMAR_VERSION`, update the link on
  the page of pgtk-sql, which names the version.
- `packages/pgtk-site/src/bin` holds the code samples, and `site/output` holds what they print. A test
  compares the two. After an intended change, run
  `UPDATE_SITE_OUTPUT=1 cargo test -p pgtk-site --test output`. The pictures at the top of the home page
  and the crate pages are written by hand, so check them against `site/output` too.

The parity figures come from `packages/pgtk-sql/baselines/target-versions` and
`packages/pgtk-analyze/baselines`. When a baseline changes, update the home page, the pages of pgtk-sql
and pgtk-analyze, `site/docs/src/testing.md`, `llms.txt` and the READMEs. Say which regression suite a figure
comes from, and don't claim that pgtk-sql accepts exactly what PostgreSQL accepts: the suite doesn't cover the
whole grammar. "Known gaps" in the README of pgtk-sql lists the known differences outside the suite. When that
list changes, check `site/docs/src/limitations.md`, `site/docs/src/testing.md`, `site/docs/src/compare.md`,
`site/home.html`, `site/crates/pgtk-sql.html`, `README.md` and `llms.txt` too. The comparison page names the versions of
the other parsers that it describes. Check it against their documentation when you update it.

On main, `.github/workflows/site.yml` publishes the site to the `gh-pages` branch. It never changes
`/benchmarks/`, which the Benchmarks workflow writes.

## Writing

Write in plain, direct language, without jokes or a theme. These habits make text read as if a language
model wrote it, so avoid them:

| Avoid | Example | Write |
|---|---|---|
| A cost or benefit added to the end of every section | "The cost is a few macros to learn." | The trade-off where it arises, or nothing |
| Denying something nobody suggested | "It is a build error, and never a warning." | "It is a build error." |
| A second sentence that only comments on the first | "This makes it fast and predictable." | One sentence, or delete the comment |
| A general opening before the real case | "Sometimes a token has two uses." | "In SQL, `AND` is an operator, but it's also part of `BETWEEN a AND b`." |
| Three items because three sounds complete | "fast, simple and predictable" | The items that matter |
| Sentences of the same length, one after another | "The parser reads a token. It looks up the action. It builds a node." | Sentences joined by how the ideas relate |
| Text about the page | "This page explains…", "Next: Nodes" | The content itself |
| A pointer as its own sentence | "See [Precedence](…)." | A link on the words that it explains |
| An overview page that lists its section | A list of every page with a description | Where to start, and why. The sidebar has the list |
| Reassurance | "You can ignore this", "one harmless exception" | The reason, once |
| Avoiding a comparison | "Which approach is clearest depends on your application." | What you write in each one |
| The slogan, repeated | "The AST is the grammar" in every introduction | The title and Key features only |
| Words that praise | "sophisticated", "powerful", or italics for emphasis | The plain name |
| Bold labels on every list item | "**No error recovery.** Invalid input gives…" | Prose, with the most important point first |
| A list of reasons or explanations | Bullets that depend on each other | A paragraph. Keep lists for steps and for items that a reader scans |

A contrast is useful when a reader is likely to mix up two things. Reference tables can stay terse and
regular.
