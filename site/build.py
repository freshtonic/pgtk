#!/usr/bin/env python3
"""Build the home page and the crate pages into site/out.

Every page uses page.html and style.css. home.html is the home page. Each file in crates/ holds the
content of one crate, and crate.html puts it in the order that all crate pages share. A file is
divided into parts by lines such as `<!-- hero -->`. The build fails if a part is missing.

Usage: site/build.py
"""

import html
import re
import shutil
from pathlib import Path

SITE = Path(__file__).resolve().parent
OUT = SITE / "out"
KEYWORDS = {
    "rust": r"\b(?:use|let|if|for|in|fn|pub|struct|impl|mut|self)\b",
    "sql": r"\b(?:SELECT|FROM|JOIN|ON|WHERE|AS)\b",
}


def parts(text):
    """Returns the named parts of a file."""
    pieces = re.split(r"^<!-- (\w+) -->\n", text, flags=re.M)
    return {name: body.strip() for name, body in zip(pieces[1::2], pieces[2::2])}


def fill(template, values):
    """Replaces each `{{name}}` with its value."""
    return re.sub(r"\{\{(\w+)\}\}", lambda match: values[match[1]], template)


def colour(match):
    """Marks the strings, comments and keywords of one code sample."""
    language, code = match[1], match[2]
    tokens = re.compile(rf'(//.*)|("[^"\n]*")|({KEYWORDS[language]})')
    marked = tokens.sub(
        lambda token: f'<span class="{"csk"[token.lastindex - 1]}">{token[0]}</span>',
        code,
    ) if "<mark" not in code else code
    return f'<pre class="{language}"><code>{marked}</code></pre>'


def write(path, title, description, content, root):
    page = fill(
        (SITE / "page.html").read_text(),
        {"script": "", **content, "title": title, "description": html.escape(description), "root": root},
    )
    page = re.sub(r'<pre class="(rust|sql)"><code>(.*?)</code></pre>', colour, page, flags=re.S)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(page)


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir()
    for name in ("style.css", "logo.svg"):
        shutil.copy(SITE / name, OUT)
    home = parts((SITE / "home.html").read_text())
    write(OUT / "index.html", "pgtk: PostgreSQL's understanding of SQL, in Rust",
          "Rust libraries that parse and type-check SQL the way PostgreSQL does, without a server.", home, "")
    template = (SITE / "crate.html").read_text()
    for source in sorted((SITE / "crates").glob("*.html")):
        crate = {"name": source.stem, **parts(source.read_text())}
        write(OUT / source.stem / "index.html", source.stem, crate["lead"], parts(fill(template, crate)), "../")


if __name__ == "__main__":
    main()
