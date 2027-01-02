#!/usr/bin/env python3
"""Build the website into site/out.

The home page, the crate pages and 404.html use page.html and style.css. home.html is the home page.
Each file in crates/ holds the content of one crate, and crate.html puts it in the order that all
crate pages share. A file is divided into parts by lines such as `<!-- hero -->`. The build fails if
a part is missing. `{{include:FILE:ANCHOR}}` is the text between the `ANCHOR` lines of that file of
the repository, or the whole file if it names no anchor. `{{badges}}` is the badges at the top of the
crate's README.

`cargo xtask railroad` draws the SQL grammar into out/pgtk-sql/grammar. The build puts the menu of
page.html above each of its pages.

The other pages are the mdBook in site/docs, built into out/docs. The build fails if an internal link
or anchor is broken. The benchmark reports are published separately, so links to them aren't checked.

Usage: site/build.py    (needs cargo, and mdbook on the PATH)
"""

import html
import os
import re
import shutil
import subprocess
import textwrap
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
OUT = SITE / "out"
# The path of the site on its domain, https://pgtk.dev.
BASE = "/"
# The PostgreSQL version whose grammar the site shows, as an option of `cargo xtask railroad`.
GRAMMAR_VERSION = "--pg19"
# The site was at this path on freshtonic.github.io. Benchmark reports published then link to it.
OLD_BASE = "pgtk"
# The logo with the letters. logo.svg is the page icon, which has only the dots.
WORDMARK = (SITE / "wordmark.svg").read_text().strip()
KEYWORDS = {
    "rust": r"\b(?:use|let|if|for|in|fn|pub|struct|impl|mut|self)\b",
}


def parts(text):
    """Returns the named parts of a file."""
    pieces = re.split(r"^<!-- (\w+) -->\n", text, flags=re.M)
    return {name: body.strip() for name, body in zip(pieces[1::2], pieces[2::2])}


def fill(template, values):
    """Replaces each `{{name}}` with its value."""
    return re.sub(r"\{\{(\w+)\}\}", lambda match: values[match[1]], template)


def include(match):
    """Returns the page text for one include."""
    name, _, anchor = match[1].partition(":")
    text = (ROOT / name).read_text()
    if anchor:
        found = re.search(rf"^ *// ANCHOR: {anchor}\n(.*?)^ *// ANCHOR_END: {anchor}\n", text, re.S | re.M)
        if not found:
            raise SystemExit(f"error: {name} has no anchor {anchor}")
        text = found[1]
    return html.escape(textwrap.dedent(text).strip(), quote=False)


def badges(name):
    """Returns the badges of a crate's README, which are lines such as `[![text](image)](link)`."""
    text = (ROOT / "packages" / name / "README.md").read_text()
    found = re.findall(r"^\[!\[([^\]]+)\]\(([^)\s]+)\)\]\(([^)\s]+)\)$", text, flags=re.M)
    if not found:
        raise SystemExit(f"error: the README of {name} has no badges")
    return "".join(
        f'<a href="{html.escape(link)}"><img src="{html.escape(image)}" alt="{html.escape(label)}" height="20"></a>'
        for label, image, link in found
    )


def colour(match):
    """Marks the strings, comments and keywords of one code sample."""
    language, code = match[1], match[2]
    tokens = re.compile(rf'(//.*)|("[^"\n]*")|({KEYWORDS[language]})')
    marked = tokens.sub(
        lambda token: f'<span class="{"csk"[token.lastindex - 1]}">{token[0]}</span>',
        code,
    )
    return f'<pre class="{language}"><code>{marked}</code></pre>'


def write(path, title, description, content, root):
    page = fill(
        (SITE / "page.html").read_text(),
        {"script": "", "wordmark": WORDMARK, **content, "title": title, "description": html.escape(description), "root": root},
    )
    page = re.sub(r"\{\{include:([^}]+)\}\}", include, page)
    page = re.sub(r'<pre class="(rust)"><code>(.*?)</code></pre>', colour, page, flags=re.S)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(page)


def grammar():
    """Draws the railroad diagrams of the SQL grammar, and adds the site's menu and icon to each page."""
    out = OUT / "pgtk-sql" / "grammar"
    subprocess.run(["cargo", "--locked", "xtask", "railroad", GRAMMAR_VERSION, "--out", out], cwd=ROOT, check=True)
    with (out / "style.css").open("a") as style:
        style.write((SITE / "grammar.css").read_text())
    menu = re.search(r"<nav .*?</nav>", (SITE / "page.html").read_text(), flags=re.S)[0]
    for path in out.rglob("*.html"):
        text = path.read_text()
        root = os.path.relpath(OUT, path.parent) + "/"
        icon = f'<link rel="icon" href="{root}logo.svg" type="image/svg+xml">\n'
        header = f'<div class="site"><div class="in">{fill(menu, {"root": root, "wordmark": WORDMARK})}</div></div>\n'
        for mark, added in (("</head>\n", icon + "</head>\n"), ("<body>\n", "<body>\n" + header)):
            if text.count(mark) != 1:
                raise SystemExit(f"error: {path} has no single {mark.strip()} for the site's menu")
            text = text.replace(mark, added)
        path.write_text(text)


def dedent_samples():
    """Removes the shared indentation of samples that mdBook takes from the middle of a function."""
    for path in (OUT / "docs").rglob("*.html"):
        text = path.read_text()
        # mdBook reports a missing sample as an error, but it still finishes the build.
        if "{{#include" in text:
            raise SystemExit(f"error: {path} has a sample that mdBook couldn't include")
        path.write_text(
            re.sub(
                r'(<code class="language-rust[^>]*>)(.*?)(?=</code>)',
                lambda match: match[1] + textwrap.dedent(match[2]),
                text,
                flags=re.S,
            )
        )


def link_title():
    """Replaces the book's title on each page with the logo, as a link to the home page."""
    title = '<h1 class="menu-title">pgtk</h1>'
    for path in (OUT / "docs").rglob("*.html"):
        text = path.read_text()
        home = os.path.relpath(OUT, path.parent)
        link = f'<h1 class="menu-title"><a href="{home}/index.html" aria-label="pgtk home">{WORDMARK}</a></h1>'
        if title in text:
            path.write_text(text.replace(title, link))
        elif 'class="menu-title"' in text:
            raise SystemExit(f"error: {path} has a title that the build can't link")


def redirect_old_paths():
    """Sends the old addresses of the home page and the benchmark list to the new ones."""
    for name in ("", "benchmarks/"):
        path = OUT / OLD_BASE / name / "index.html"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            f'<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8">\n<title>pgtk</title>\n'
            f'<meta http-equiv="refresh" content="0; url={BASE}{name}">\n</head><body>\n'
            f'<p>This page moved to <a href="{BASE}{name}">pgtk.dev{BASE}{name}</a>.</p>\n</body></html>\n'
        )


class Page(HTMLParser):
    """Collects the anchors and the links of one page."""

    def __init__(self, path):
        super().__init__()
        self.ids, self.links = set(), set()
        self.feed(path.read_text())

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if name == "id":
                self.ids.add(value)
            elif name in ("href", "src") and value:
                self.links.add(value)


def check_links():
    """Stops the build if a page links to a page, file or anchor that isn't in the site."""
    pages = {path: Page(path) for path in OUT.rglob("*.html")}
    broken = []
    for path, page in pages.items():
        for link in page.links:
            url = urlsplit(link)
            if url.scheme or url.netloc:
                continue
            name = unquote(url.path)
            if name.startswith(BASE):
                target = OUT / name.removeprefix(BASE)
            else:
                target = path.parent / name if name else path
            target = target.resolve()
            if target.is_relative_to(OUT / "benchmarks"):
                continue
            if target.is_dir():
                target /= "index.html"
            anchor = unquote(url.fragment)
            if not target.is_file() or (anchor and target in pages and anchor not in pages[target].ids):
                broken.append(f"error: {path.relative_to(OUT)} has a broken link to {link}")
    if broken:
        raise SystemExit("\n".join(sorted(broken)))
    print(f"checked the links of {len(pages)} pages")


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir()
    for name in ("style.css", "logo.svg", "wordmark.svg"):
        shutil.copy(SITE / name, OUT)
    home = parts((SITE / "home.html").read_text())
    write(OUT / "index.html", "pgtk: PostgreSQL's understanding of SQL, in Rust",
          "Rust libraries that parse and type-check SQL the way PostgreSQL does, without a server.", home, "")
    template = (SITE / "crate.html").read_text()
    for source in sorted((SITE / "crates").glob("*.html")):
        crate = {"name": source.stem, "logo": (SITE / "logos" / f"{source.stem}.svg").read_text().strip(), "badges": badges(source.stem), **parts(source.read_text())}
        write(OUT / source.stem / "index.html", source.stem, crate["lead"], parts(fill(template, crate)), "../")
    grammar()
    missing = parts((SITE / "404.html").read_text())
    write(OUT / "404.html", "Page not found - pgtk", "There is no page at this address.", missing, BASE)

    # mdBook takes the page icon from the theme directory; Git ignores this copy.
    shutil.copy(SITE / "logo.svg", SITE / "docs" / "theme" / "favicon.svg")
    subprocess.run(["mdbook", "build", SITE / "docs", "--dest-dir", OUT / "docs"], check=True)
    dedent_samples()
    link_title()
    redirect_old_paths()
    check_links()


if __name__ == "__main__":
    main()
