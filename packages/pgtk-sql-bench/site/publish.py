#!/usr/bin/env python3
"""Adds one benchmark report to the GitHub Pages site (the gh-pages branch).

    publish.py --report DIR --site DIR [--tag TAG] [--latest true|false]

The report directory is what `pgtk-sql-bench` writes. The report goes to
`benchmarks/<tag>/` for a release, else to `benchmarks/runs/<time>-<sha>/`, and with
`--latest true` also to `benchmarks/latest/`. `benchmarks/index.json` lists every published
report with the path of its data.json, so that a later page can draw a trend, and
`benchmarks/index.html` links them. The Benchmarks workflow runs this script.
"""

import argparse
import html
import json
import shutil
from pathlib import Path

FILES = ["index.html", "report.md", "full-corpus.svg", "head-to-head.svg", "data.json"]


def copy_report(report: Path, dest: Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    for name in FILES:
        shutil.copy2(report / name, dest / name)


def headline(data: dict) -> str:
    rows = {row["engine"]: row for row in data["full_corpus"]}
    parts = []
    for engine, label in [("pgtk-sql", "pgtk-sql"), ("postgres", "PostgreSQL"),
                          ("pg_query-parse", "pg_query"), ("sqlparser", "sqlparser")]:
        row = rows.get(engine)
        if row:
            parts.append(f"{label} {row['throughput_mib_s']:.1f} MiB/s")
    return ", ".join(parts)


def write_index(benchmarks: Path, entries: list) -> None:
    (benchmarks / "index.json").write_text(json.dumps({"reports": entries}, indent=2) + "\n")
    items = []
    for entry in entries:
        name = entry["release"] or f"commit {entry['commit'][:8]}"
        items.append(
            f'<li><a href="{html.escape(entry["path"])}/">{html.escape(name)}</a> '
            f'<span>{html.escape(entry["timestamp"])}</span><br>'
            f'<small>{html.escape(entry["headline"])}</small></li>'
        )
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>pgtk parser benchmarks</title>
<style>
@import url('https://fonts.googleapis.com/css2?family=Source+Sans+3:wght@400;600&family=Source+Serif+4:opsz,wght@8..60,600&display=swap');
body {{ margin: 0; background: #fff; color: #1d1417; font: 16px/1.55 'Source Sans 3', system-ui, sans-serif; }}
nav {{ background: #f3f0f1; padding: 14px 16px; }}
nav a {{ color: #1d1417; font: 600 22px 'Source Serif 4', Georgia, serif; text-decoration: none; }}
h1 {{ font-family: 'Source Serif 4', Georgia, serif; font-weight: 600; }}
main {{ max-width: 760px; margin: 0 auto; padding: 24px 16px 64px; }}
main a {{ color: #9b1030; }}
li {{ margin: 10px 0; }}
span, small {{ color: #5a4d51; }}
</style>
</head>
<body>
<nav><a href="/pgtk/">pgtk</a></nav>
<main>
<h1>pgtk parser benchmarks</h1>
<p>pgtk-sql, its flat AST, PostgreSQL's raw parser, pg_query.rs and sqlparser-rs on the whole
PostgreSQL regression corpus. <a href="latest/">The latest release</a>. Each report compares the
engines of one run; the absolute numbers of two runs do not compare.
<a href="index.json">index.json</a> lists every report and its data.json.</p>
<ul>
{chr(10).join(items)}
</ul>
</main>
</body>
</html>
"""
    (benchmarks / "index.html").write_text(page)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--site", type=Path, required=True)
    parser.add_argument("--tag", default="")
    parser.add_argument("--latest", default="false")
    args = parser.parse_args()

    data = json.loads((args.report / "data.json").read_text())
    benchmarks = args.site / "benchmarks"
    if args.tag:
        path = args.tag
    else:
        path = f"runs/{data['timestamp'].replace(':', '-')}-{data['commit'][:8]}"
    copy_report(args.report, benchmarks / path)
    if args.latest == "true":
        copy_report(args.report, benchmarks / "latest")

    index = benchmarks / "index.json"
    entries = json.loads(index.read_text())["reports"] if index.exists() else []
    entries = [e for e in entries if e["path"] != path]
    entries.append({
        "path": path,
        "release": data.get("release") or args.tag or None,
        "timestamp": data["timestamp"],
        "commit": data["commit"],
        "data": f"{path}/data.json",
        "headline": headline(data),
    })
    entries.sort(key=lambda e: e["timestamp"], reverse=True)
    write_index(benchmarks, entries)
    (args.site / ".nojekyll").touch()
    print(f"published benchmarks/{path}/" + (" and benchmarks/latest/" if args.latest == "true" else ""))


if __name__ == "__main__":
    main()
