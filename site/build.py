"""Build the Kakoi documentation site without a server or remote content."""

from __future__ import annotations

import argparse
from html import escape
from html.parser import HTMLParser
from pathlib import Path
import re
import subprocess
from urllib.parse import urlsplit, unquote

ROOT = Path(__file__).resolve().parents[1]
CONTENT = ROOT / "site" / "content"
PAGES = ("", "setup", "learn", "learn/clock", "reference", "reference/cli")
LANGUAGES = ("en", "ja")
LABELS = {
    "en": {"": "Overview", "setup": "Install", "learn": "Learn", "learn/clock": "First program",
           "reference": "Reference", "reference/cli": "CLI commands"},
    "ja": {"": "概要", "setup": "インストール", "learn": "学ぶ", "learn/clock": "最初のプログラム",
           "reference": "リファレンス", "reference/cli": "CLI コマンド"},
}
TEXT = {
    "en": {"skip": "Skip to content", "menu": "Chapters", "outline": "On this page",
           "edit": "Edit this page", "previous": "Previous", "next": "Next",
           "copy": "Copy", "copied": "Copied", "alternate": "日本語",
           "preview": "Development preview · compiler v0.3.0 is not released"},
    "ja": {"skip": "本文へ", "menu": "章一覧", "outline": "このページの目次",
           "edit": "このページを編集", "previous": "前へ", "next": "次へ",
           "copy": "コピー", "copied": "コピーしました", "alternate": "English",
           "preview": "開発プレビュー · コンパイラ v0.3.0 は未リリースです"},
}


class Headings(HTMLParser):
    def __init__(self):
        super().__init__()
        self.headings: list[tuple[str, str]] = []
        self.current: str | None = None
        self.value: list[str] = []

    def handle_starttag(self, tag, attrs):
        if tag in ("h2", "h3"):
            self.current = dict(attrs).get("id")
            self.value = []

    def handle_data(self, data):
        if self.current is not None:
            self.value.append(data)

    def handle_endtag(self, tag):
        if tag in ("h2", "h3") and self.current is not None:
            self.headings.append((self.current, "".join(self.value)))
            self.current = None


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links: list[str] = []
        self.ids: set[str] = set()

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if "id" in values:
            self.ids.add(values["id"])
        if tag in ("a", "link") and "href" in values:
            self.links.append(values["href"])
        if tag in ("script", "img") and "src" in values:
            self.links.append(values["src"])


def url(base: str, lang: str, page: str) -> str:
    return f"{base}{lang}/{page + '/' if page else ''}"


def render(source: Path) -> str:
    result = subprocess.run(
        ["pandoc", "--from=gfm", "--to=html5", "--wrap=none", str(source)],
        check=True, capture_output=True, text=True,
    )
    return result.stdout


def build(output: Path, base: str) -> None:
    if not re.fullmatch(r"/(?:[a-zA-Z0-9_-]+/)*", base):
        raise ValueError("base must be an absolute directory URL, e.g. /Kakoi/")
    output.mkdir(parents=True, exist_ok=True)
    for name in ("style.css", "site.js", "install.sh"):
        (output / name).write_bytes((ROOT / "site" / name).read_bytes())
    for lang in LANGUAGES:
        for i, page in enumerate(PAGES):
            source = CONTENT / lang / (page or "index")
            source = source.with_suffix(".md")
            body = render(source)
            headings = Headings()
            headings.feed(body)
            t = TEXT[lang]
            other = "ja" if lang == "en" else "en"
            sidebar = "".join(
                f'<li><a href="{url(base, lang, p)}"'
                f'{" aria-current=\"page\"" if p == page else ""}>'
                f'{escape(LABELS[lang][p])}</a></li>' for p in PAGES
            )
            outline = "".join(
                f'<li><a href="#{escape(anchor, quote=True)}">{escape(label)}</a></li>'
                for anchor, label in headings.headings
            )
            neighbors = "".join(
                f'<a href="{url(base, lang, PAGES[j])}">{escape(t[key])}: '
                f'{escape(LABELS[lang][PAGES[j]])}</a>'
                for j, key in ((i - 1, "previous"), (i + 1, "next"))
                if 0 <= j < len(PAGES)
            )
            edit = f"https://github.com/Saku0512/Kakoi/edit/release/v0.3.0/{source.relative_to(ROOT).as_posix()}"
            page_html = f'''<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(LABELS[lang][page])} · Kakoi</title>
<link rel="stylesheet" href="{base}style.css">
<link rel="alternate" hreflang="{other}" href="{url(base, other, page)}">
<link rel="alternate" hreflang="{lang}" href="{url(base, lang, page)}">
<script src="{base}site.js" defer></script></head>
<body><a class="skip" href="#content">{t['skip']}</a>
<header><a class="brand" href="{url(base, lang, '')}">Kakoi</a>
<nav aria-label="Language"><a lang="{other}" hreflang="{other}" href="{url(base, other, page)}">{t['alternate']}</a></nav></header>
<p class="preview" role="status">{t['preview']}</p>
<div class="layout"><nav class="chapters" aria-label="{t['menu']}">
<details open><summary>{t['menu']}</summary><ul>{sidebar}</ul></details></nav>
<aside class="outline" aria-label="{t['outline']}"><details open><summary>{t['outline']}</summary><ul>{outline}</ul></details></aside>
<main id="content" tabindex="-1"><article>{body}</article>
<nav class="neighbors" aria-label="{t['menu']}">{neighbors}</nav>
<footer><a href="{escape(edit, quote=True)}">{t['edit']}</a></footer></main>
</div>
<script type="application/json" id="copy-labels">{{"copy":"{t['copy']}","copied":"{t['copied']}"}}</script>
</body></html>'''
            destination = output / lang / page / "index.html"
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(page_html, encoding="utf-8")
    (output / "index.html").write_text(
        '<!doctype html><html lang="en"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        '<title>Kakoi documentation</title><link rel="stylesheet" href="'
        + base + 'style.css"></head><body class="welcome"><main><h1>Kakoi</h1>'
        '<p class="preview">Development preview / 開発プレビュー · compiler v0.3.0 is not released / コンパイラ v0.3.0 は未リリースです</p>'
        '<p>Choose a language / 言語を選択</p><p><a href="' + url(base, "en", "")
        + '">English</a> · <a href="' + url(base, "ja", "")
        + '">日本語</a></p></main></body></html>', encoding="utf-8")
    check(output, base)


def check(output: Path, base: str) -> None:
    pages = list(output.rglob("*.html"))
    parsed = {}
    for file in pages:
        parser = Links()
        parser.feed(file.read_text(encoding="utf-8"))
        parsed[file] = parser
    for file, parser in parsed.items():
        for href in parser.links:
            target = urlsplit(href)
            if target.scheme or target.netloc or href.startswith(("mailto:", "tel:")):
                continue
            if not target.path and target.fragment:
                dest = file
            elif target.path.startswith(base):
                relative = unquote(target.path[len(base):])
                dest = (output / relative).resolve()
                if dest.is_dir():
                    dest /= "index.html"
            else:
                raise ValueError(f"{file}: link escapes site base: {href}")
            if not dest.is_relative_to(output) or not dest.is_file():
                raise ValueError(f"{file}: broken site link: {href}")
            if target.fragment and unquote(target.fragment) not in parsed[dest].ids:
                raise ValueError(f"{file}: missing heading: {href}")
    expected = 1 + len(LANGUAGES) * len(PAGES)
    if len(pages) != expected:
        raise ValueError(f"expected {expected} pages, found {len(pages)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "site" / "_build")
    parser.add_argument("--base", default="/Kakoi/")
    args = parser.parse_args()
    build(args.output.resolve(), args.base)
