"""Build the Kakoi documentation site without a server or remote content."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from functools import cache
from html import escape
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess
from urllib.parse import urlsplit, unquote

ROOT = Path(__file__).resolve().parents[1]
RELEASES = ROOT / "site" / "releases"
LANGUAGES = ("en", "ja")
COMPILER_VERSION = "v0.3.0"
LANGUAGE_EDITION = "v0.3.0"
PUBLISHED_COMPILER_VERSION = "v0.2.0"
DOCUMENTED_RELEASES = {
    COMPILER_VERSION: {
        "content": RELEASES / COMPILER_VERSION,
        "edition": LANGUAGE_EDITION,
    },
}
DOCUMENTED_VERSIONS = tuple(DOCUMENTED_RELEASES)
CONTENT = DOCUMENTED_RELEASES[COMPILER_VERSION]["content"]


@dataclass(frozen=True)
class Page:
    route: str
    en_label: str
    ja_label: str
    section: str
    layout: str
    book_part: str | None = None


PAGES = (
    Page("", "Overview", "概要", "home", "home"),
    Page("setup", "Install", "インストール", "install", "docs"),
    Page("learn", "Learn", "学ぶ", "learn", "book"),
    Page("learn/philosophy", "Design philosophy", "設計思想",
         "learn", "book", "start"),
    Page("learn/getting-started", "Getting started", "はじめに",
         "learn", "book", "start"),
    Page("learn/bindings-and-values", "Bindings and values", "束縛と値",
         "learn", "book", "start"),
    Page("learn/types", "Type map", "型の全体像", "learn", "book", "types"),
    Page("learn/numbers", "Numbers", "数値", "learn", "book", "types"),
    Page("learn/bool-char-string", "Bool, char, and string", "bool・char・string",
         "learn", "book", "types"),
    Page("learn/arrays-records-enums", "Arrays, records, and enums",
         "配列・レコード・列挙", "learn", "book", "model"),
    Page("learn/named-types", "Named types", "名前付き型",
         "learn", "book", "model"),
    Page("learn/constraints", "Constraints", "制約",
         "learn", "book", "model"),
    Page("learn/boundary-behavior", "Boundary behavior", "境界動作",
         "learn", "book", "model"),
    Page("learn/control-flow", "Control flow and functions", "制御フローと関数",
         "learn", "book", "programs"),
    Page("learn/sets-and-sampling", "Sets and sampling", "集合とサンプリング",
         "learn", "book", "programs"),
    Page("learn/diagnostics", "Reading diagnostics", "診断を読む",
         "learn", "book", "programs"),
    Page("learn/clock", "First program", "最初のプログラム", "learn", "book"),
    Page("learn/reservation", "Reservation tutorial", "予約チュートリアル",
         "learn", "book", "more"),
    Page("learn/next-steps", "Next steps", "次のステップ",
         "learn", "book", "more"),
    Page("language", "Language", "言語", "language", "docs"),
    Page("tools", "Tools", "ツール", "tools", "docs"),
    Page("diagnostics", "Diagnostics", "診断", "reference", "docs"),
    Page("reference", "Reference", "リファレンス", "reference", "docs"),
    Page("reference/language", "Language specification", "言語仕様",
         "reference", "docs"),
    Page("reference/compiler", "Compiler reference", "コンパイラリファレンス",
         "reference", "docs"),
    Page("reference/cli", "CLI commands", "CLI コマンド", "reference", "docs"),
)
_PAGES_BY_ROUTE = {page.route: page for page in PAGES}


def routes() -> tuple[str, ...]:
    return tuple(page.route for page in PAGES)


def page_for(route: str) -> Page:
    return _PAGES_BY_ROUTE[route]


def label(page: Page, lang: str) -> str:
    if lang == "en":
        return page.en_label
    if lang == "ja":
        return page.ja_label
    raise ValueError(f"unsupported language: {lang}")


TEXT = {
    "en": {"skip": "Skip to content", "menu": "Chapters", "sequence": "Page sequence",
           "outline": "On this page",
           "edit": "Edit this page", "previous": "Previous", "next": "Next",
           "copy": "Copy", "copied": "Copied", "alternate": "日本語",
           "menu_button": "Menu",
           "search": "Search documentation", "search_results": "Search results",
           "compiler": "Compiler", "edition": "Language edition",
           "preview": "Development preview · compiler {version} is not released"},
    "ja": {"skip": "本文へ", "menu": "章一覧", "sequence": "ページの前後",
           "outline": "このページの目次",
           "edit": "このページを編集", "previous": "前へ", "next": "次へ",
           "copy": "コピー", "copied": "コピーしました", "alternate": "English",
           "menu_button": "メニュー",
           "search": "ドキュメントを検索", "search_results": "検索結果",
           "compiler": "コンパイラ", "edition": "言語エディション",
           "preview": "開発プレビュー · コンパイラ {version} は未リリースです"},
}

BOOK_PARTS = (
    ("start", "Getting started", "はじめに"),
    ("types", "Fundamental types", "基本の型"),
    ("model", "The Kakoi model", "Kakoi のモデル"),
    ("programs", "Building programs", "プログラムを組み立てる"),
    ("more", "Going further", "さらに学ぶ"),
)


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


class SearchSections(HTMLParser):
    """Collect searchable text under each rendered heading."""

    def __init__(self, page_url: str):
        super().__init__()
        self.page_url = page_url
        self.entries: list[dict[str, str]] = []
        self.anchor = ""
        self.heading = ""
        self.heading_level = 0
        self.text: list[str] = []

    def flush(self):
        if self.heading:
            suffix = f"#{self.anchor}" if self.anchor else ""
            text = " ".join(" ".join(self.text).split())
            self.entries.append({
                "title": self.heading,
                "url": self.page_url + suffix,
                "text": f"{self.heading} {text}".strip(),
            })

    def handle_starttag(self, tag, attrs):
        if tag in ("h1", "h2", "h3"):
            self.flush()
            self.anchor = "" if tag == "h1" else dict(attrs).get("id", "")
            self.heading = ""
            self.heading_level = int(tag[1])
            self.text = []

    def handle_data(self, data):
        if self.heading_level:
            self.heading += data
        elif self.heading:
            self.text.append(data)

    def handle_endtag(self, tag):
        if self.heading_level and tag == f"h{self.heading_level}":
            self.heading = " ".join(self.heading.split())
            self.heading_level = 0

    def finish(self):
        self.flush()
        return self.entries


def url(base: str, lang: str, page: str) -> str:
    return f"{base}{lang}/{page + '/' if page else ''}"


def global_navigation(base: str, lang: str, current: Page) -> str:
    primary = "Primary" if lang == "en" else "主要ナビゲーション"
    links = []
    for route in ("setup", "learn", "language", "tools", "reference"):
        target = page_for(route)
        active = ' aria-current="page"' if current.section == target.section else ""
        links.append(
            f'<li><a href="{url(base, lang, route)}"{active}>'
            f'{escape(label(target, lang))}</a></li>'
        )
    links.append(
        '<li><a href="https://github.com/Saku0512/Kakoi">GitHub</a></li>'
    )
    menu_label = TEXT[lang]["menu_button"]
    return (
        f'<nav class="global-nav" aria-label="{primary}">'
        f'<button class="menu-button" type="button" aria-controls="global-links" '
        f'aria-expanded="false">{menu_label}</button>'
        f'<ul id="global-links" class="global-links">{"".join(links)}</ul></nav>'
    )


def book_pages() -> tuple[Page, ...]:
    """Return the cover and listed chapters, excluding compatibility routes."""
    return tuple(
        page for page in PAGES
        if page.route == "learn" or page.book_part is not None
    )


def book_navigation(base: str, lang: str, current: Page) -> str:
    navigation_label = "Kakoi Book chapters" if lang == "en" else "Kakoi Book の章"
    cover_label = "The Kakoi Book" if lang == "en" else "Kakoi Book"
    cover = page_for("learn")
    cover_current = ' aria-current="page"' if current == cover else ""
    parts = []
    for key, en_label, ja_label in BOOK_PARTS:
        chapters = [page for page in PAGES if page.book_part == key]
        if not chapters:
            continue
        part_label = en_label if lang == "en" else ja_label
        links = "".join(
            f'<li><a href="{url(base, lang, chapter.route)}"'
            f'{" aria-current=\"page\"" if chapter == current else ""}>'
            f'{escape(label(chapter, lang))}</a></li>'
            for chapter in chapters
        )
        parts.append(
            f'<section class="book-part"><p class="book-part-title">{escape(part_label)}</p>'
            f'<ol>{links}</ol></section>'
        )
    return (
        f'<nav class="book-nav" aria-label="{navigation_label}">'
        f'<a class="book-cover-link" href="{url(base, lang, cover.route)}"'
        f'{cover_current}>{cover_label}</a>{"".join(parts)}</nav>'
    )


def page_source(content: Path, lang: str, page: str) -> Path:
    if lang == "en" and page == "reference/language":
        return ROOT / "docs" / "language-specification.md"
    if lang == "en" and page == "reference/compiler":
        return ROOT / "docs" / "compiler.md"
    return (content / lang / (page or "index")).with_suffix(".md")


def localize_document_links(body: str, source: Path, base: str, lang: str) -> str:
    """Keep documentation links on-site while retaining source-code links."""
    local_pages = {
        (ROOT / "docs" / "language-specification.md").resolve(): "reference/language",
        (ROOT / "docs" / "compiler.md").resolve(): "reference/compiler",
        (ROOT / "docs" / "guide.md").resolve(): "learn",
        (ROOT / "docs" / "guide.ja.md").resolve(): "learn",
        (ROOT / "docs" / "tutorial.md").resolve(): "learn",
        (ROOT / "docs" / "compatibility.md").resolve(): "diagnostics",
        (ROOT / "docs" / "native_distribution.md").resolve(): "setup",
        (ROOT / "docs" / "native-platforms.md").resolve(): "setup",
        (ROOT / "docs" / "install.md").resolve(): "setup",
        (ROOT / "README.md").resolve(): "",
        (ROOT / "README.ja.md").resolve(): "",
    }

    def replace(match: re.Match[str]) -> str:
        href = match.group(1)
        if href.startswith(("#", "/", "https://", "http://", "mailto:", "tel:")):
            return match.group(0)
        path, marker, fragment = href.partition("#")
        resolved = (source.parent / unquote(path)).resolve()
        if resolved in local_pages:
            localized_lang = "ja" if resolved == (ROOT / "README.ja.md").resolve() else lang
            target = url(base, localized_lang, local_pages[resolved])
            if marker:
                target += f"#{fragment}"
            return f'href="{target}"'
        try:
            relative = resolved.relative_to(ROOT).as_posix()
        except ValueError:
            return match.group(0)
        target = f"https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/{relative}"
        if marker:
            target += f"#{fragment}"
        return f'href="{target}"'

    return re.sub(r'href="([^"]+)"', replace, body)


def version_selector(base: str, lang: str, page: str, versions: tuple[str, ...]) -> str:
    if len(versions) < 2:
        return ""
    label = "Compiler version" if lang == "en" else "コンパイラ版"
    links = "".join(
        f'<li><a href="{url(f"{base}{version}/", lang, page)}">{escape(version)}</a></li>'
        for version in versions
    )
    return f'<nav class="versions" aria-label="{label}"><ul>{links}</ul></nav>'


def qualify_compiler(compiler: Path, version: str) -> None:
    result = subprocess.run(
        [str(compiler), "--version"], check=True, capture_output=True, text=True,
    )
    match = re.match(r"^kakoi (\d+\.\d+\.\d+) \|", result.stdout)
    if match is None:
        raise ValueError("compiler returned an unrecognized version banner")
    expected = version.removeprefix("v")
    if match.group(1) != expected:
        raise ValueError(f"compiler reports {match.group(1)}, expected {expected}")


@cache
def render(source: Path) -> str:
    result = subprocess.run(
        ["pandoc", "--from=gfm+attributes", "--to=html5", "--wrap=none", str(source)],
        check=True, capture_output=True, text=True,
    )
    return result.stdout


def portal_footer(base: str, lang: str, edit_url: str, route: str = "") -> str:
    other = "ja" if lang == "en" else "en"
    if lang == "en":
        documentation = "Documentation"
        project = "Project"
        policies = "Policies"
        tools = "Tools"
        reference = "Reference"
        specification = "Language specification"
        repository = "Repository"
        releases = "Releases"
        contribute = "Contribute"
        security = "Security"
        license_label = "License"
        alternate = "日本語"
        edit = "Edit this page"
    else:
        documentation = "ドキュメント"
        project = "プロジェクト"
        policies = "ポリシー"
        tools = "ツール"
        reference = "リファレンス"
        specification = "言語仕様"
        repository = "リポジトリ"
        releases = "リリース"
        contribute = "コントリビュート"
        security = "セキュリティ"
        license_label = "ライセンス"
        alternate = "English"
        edit = "このページを編集"
    return f'''<footer class="portal-footer"><div class="footer-inner">
<nav class="footer-group" aria-label="{documentation}"><h2>{documentation}</h2>
<a href="{url(base, lang, 'learn')}">{documentation}</a>
<a href="{url(base, lang, 'tools')}">{tools}</a>
<a href="{url(base, lang, 'reference')}">{reference}</a>
<a href="{url(base, lang, 'reference/language')}">{specification}</a></nav>
<nav class="footer-group" aria-label="{project}"><h2>{project}</h2>
<a href="https://github.com/Saku0512/Kakoi">{repository}</a>
<a href="https://github.com/Saku0512/Kakoi/releases">{releases}</a>
<a href="https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/CONTRIBUTING.md">{contribute}</a></nav>
<nav class="footer-group" aria-label="{policies}"><h2>{policies}</h2>
<a href="https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/SECURITY.md">{security}</a>
<a href="https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/LICENSE">{license_label}</a></nav>
<div class="footer-utility"><a lang="{other}" hreflang="{other}" href="{url(base, other, route)}">{alternate}</a>
<a href="{escape(edit_url, quote=True)}">{edit}</a></div>
</div></footer>'''


def render_home_layout(body: str, base: str, lang: str, edit_url: str) -> str:
    return (
        f'<main id="content" tabindex="-1"><article class="home">{body}</article></main>'
        f'{portal_footer(base, lang, edit_url)}'
    )


def build_pages(output: Path, base: str, site_base: str, content: Path,
                compiler_version: str, language_edition: str, preview: bool) -> None:
    output.mkdir(parents=True, exist_ok=True)
    for name in ("style.css", "site.js", "install.sh"):
        (output / name).write_bytes((ROOT / "site" / name).read_bytes())
    (output / "favicon.svg").write_bytes((ROOT / "assets" / "kakoi.svg").read_bytes())
    for lang in LANGUAGES:
        search_entries = []
        for i, page in enumerate(PAGES):
            route = page.route
            source = page_source(content, lang, route)
            body = render(source)
            body = body.replace('href="/Kakoi/', f'href="{base}')
            body = localize_document_links(body, source, base, lang)
            headings = Headings()
            headings.feed(body)
            t = TEXT[lang]
            other = "ja" if lang == "en" else "en"
            sidebar = "".join(
                f'<li><a href="{url(base, lang, candidate.route)}"'
                f'{" aria-current=\"page\"" if candidate == page else ""}>'
                f'{escape(label(candidate, lang))}</a></li>' for candidate in PAGES
            )
            outline = "".join(
                f'<li><a href="#{escape(anchor, quote=True)}">{escape(label)}</a></li>'
                for anchor, label in headings.headings
            )
            neighbors = "".join(
                f'<a href="{url(base, lang, PAGES[j].route)}">{escape(t[key])}: '
                f'{escape(label(PAGES[j], lang))}</a>'
                for j, key in ((i - 1, "previous"), (i + 1, "next"))
                if 0 <= j < len(PAGES)
            )
            edit = ("https://github.com/Saku0512/Kakoi/edit/release/v0.3.0/"
                    f"{source.relative_to(ROOT).as_posix()}")
            search = f'''<form class="search" role="search"><label class="search-label" for="search-{lang}">{t['search']}</label>
<input id="search-{lang}" type="search" autocomplete="off" placeholder="{t['search']}"><div class="search-results" aria-label="{t['search_results']}" hidden></div></form>'''
            versions = version_selector(site_base, lang, route, DOCUMENTED_VERSIONS)
            preview_status = t["preview"].format(version=compiler_version)
            preview_html = f'<p class="preview" role="status">{preview_status}</p>' if preview else ""
            navigation = global_navigation(base, lang, page)
            brand_current = ' aria-current="page"' if page.section == "home" else ""
            body_class = f"page-{page.layout}"
            article_class = "home" if page.layout == "home" else "documentation"
            if page.layout == "home":
                page_content = render_home_layout(body, base, lang, edit)
            elif page.layout == "book":
                listed_pages = book_pages()
                if page in listed_pages:
                    book_index = listed_pages.index(page)
                    neighbors = "".join(
                        f'<a href="{url(base, lang, listed_pages[j].route)}">'
                        f'{escape(t[key])}: {escape(label(listed_pages[j], lang))}</a>'
                        for j, key in ((book_index - 1, "previous"),
                                       (book_index + 1, "next"))
                        if 0 <= j < len(listed_pages)
                    )
                else:
                    neighbors = ""
                page_content = f'''<div class="book-layout">
{book_navigation(base, lang, page)}
<main id="content" class="book-content" tabindex="-1"><article class="documentation">{body}</article>
<nav class="neighbors" aria-label="{t['sequence']}">{neighbors}</nav>
</main>
<aside class="book-outline" aria-label="{t['outline']}"><details open><summary>{t['outline']}</summary><ul>{outline}</ul></details></aside>
</div>'''
            else:
                page_content = f'''<div class="layout"><nav class="chapters" aria-label="{t['menu']}">
<details open><summary>{t['menu']}</summary><ul>{sidebar}</ul></details></nav>
<aside class="outline" aria-label="{t['outline']}"><details open><summary>{t['outline']}</summary><ul>{outline}</ul></details></aside>
<main id="content" tabindex="-1"><article class="{article_class}">{body}</article>
<nav class="neighbors" aria-label="{t['sequence']}">{neighbors}</nav>
</main>
</div>'''
            if page.layout != "home":
                page_content += portal_footer(base, lang, edit, route)
            page_html = f'''<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(label(page, lang))} · Kakoi</title>
<meta name="theme-color" content="#181a1b">
<link rel="icon" href="{base}favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="{base}style.css">
<link rel="alternate" hreflang="{other}" href="{url(base, other, route)}">
<link rel="alternate" hreflang="{lang}" href="{url(base, lang, route)}">
<script src="{base}site.js" defer></script></head>
<body class="{body_class}" data-compiler-version="{compiler_version}" data-language-edition="{language_edition}" data-search-index="{base}search-index.{lang}.json"><a class="skip" href="#content">{t['skip']}</a>
<header class="site-header"><a class="brand" href="{url(base, lang, '')}"{brand_current}><img src="{base}favicon.svg" alt="" width="32" height="32"><span>Kakoi</span></a>
{navigation}{search}{versions}<nav class="locale" aria-label="Language"><a lang="{other}" hreflang="{other}" href="{url(base, other, route)}">{t['alternate']}</a></nav></header>
{preview_html}
<p class="release-context"><span>{t['compiler']}: {compiler_version}</span><span>{t['edition']}: {language_edition}</span></p>
{page_content}
<script type="application/json" id="copy-labels">{{"copy":"{t['copy']}","copied":"{t['copied']}"}}</script>
</body></html>'''
            destination = output / lang / route / "index.html"
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(page_html, encoding="utf-8")
            sections = SearchSections(url(base, lang, route))
            sections.feed(body)
            search_entries.extend(sections.finish())
        (output / f"search-index.{lang}.json").write_text(
            json.dumps(search_entries, ensure_ascii=False, separators=(",", ":")),
            encoding="utf-8",
        )
    landing_preview = (f'<p class="preview">Development preview / 開発プレビュー · '
                       f'compiler {compiler_version} is not released / '
                       f'コンパイラ {compiler_version} は未リリースです</p>' if preview else "")
    (output / "index.html").write_text(
        f'<!doctype html><html lang="en" data-compiler-version="{compiler_version}" data-language-edition="{language_edition}"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        '<title>Kakoi documentation</title><link rel="stylesheet" href="'
        + base + 'style.css"></head><body class="welcome"><main><h1>Kakoi</h1>'
        + landing_preview
        + '<p>Choose a language / 言語を選択</p><p><a href="' + url(base, "en", "")
        + '">English</a> · <a href="' + url(base, "ja", "")
        + '">日本語</a></p></main></body></html>', encoding="utf-8")


def write_default_root(output: Path, base: str, published_version: str | None = None) -> None:
    """Serve the English overview at the project root without a language gate."""
    del base, published_version
    (output / "index.html").write_bytes((output / "en" / "index.html").read_bytes())


def build(output: Path, base: str, published_version: str | None = None) -> None:
    if not re.fullmatch(r"/(?:[a-zA-Z0-9_-]+/)*", base):
        raise ValueError("base must be an absolute directory URL, e.g. /Kakoi/")
    if published_version is not None and published_version not in DOCUMENTED_RELEASES:
        raise ValueError(f"undocumented compiler release: {published_version}")
    default_version = published_version or COMPILER_VERSION
    current = DOCUMENTED_RELEASES[default_version]
    qualified_version = published_version or PUBLISHED_COMPILER_VERSION
    current_preview = default_version != qualified_version
    build_pages(output, base, base, current["content"], default_version,
                current["edition"], current_preview)
    write_default_root(output, base, published_version)
    for version, release in DOCUMENTED_RELEASES.items():
        preview = version != qualified_version
        version_output = output / version
        build_pages(version_output, f"{base}{version}/", base, release["content"],
                    version, release["edition"], preview)
        write_default_root(version_output, f"{base}{version}/", published_version)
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
    expected = (1 + len(DOCUMENTED_RELEASES)) * (1 + len(LANGUAGES) * len(PAGES))
    if len(pages) != expected:
        raise ValueError(f"expected {expected} pages, found {len(pages)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "site" / "_build")
    parser.add_argument("--base", default="/Kakoi/")
    parser.add_argument("--published-version")
    parser.add_argument("--compiler", type=Path)
    args = parser.parse_args()
    if (args.published_version is None) != (args.compiler is None):
        parser.error("--published-version and --compiler must be used together")
    if args.published_version is not None:
        qualify_compiler(args.compiler.resolve(), args.published_version)
    build(args.output.resolve(), args.base, args.published_version)
