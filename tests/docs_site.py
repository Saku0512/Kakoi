"""Integration checks for the checked-in bilingual static website."""

from html.parser import HTMLParser
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / "site"
LANGUAGES = ("en", "ja")
BOOK_ROUTES = (
    "philosophy", "getting-started", "bindings-and-values", "types", "numbers",
    "bool-char-string", "arrays-records-enums", "named-types", "constraints",
    "boundary-behavior", "control-flow", "sets-and-sampling", "diagnostics",
    "reservation", "next-steps",
)

sys.path.insert(0, str(ROOT))
from scripts import build_search_index, prepare_site, site_walkthrough


class Document(HTMLParser):
    def __init__(self):
        super().__init__()
        self.lang = ""
        self.main_count = 0
        self.h1_count = 0
        self.headings = []
        self.ids = set()
        self.hrefs = []
        self.scripts = []
        self.styles = []
        self.icons = []
        self.meta = {}
        self.body = {}
        self.in_article = False
        self.article_text = []
        self.current_pages = 0
        self.positive_tabindex = []
        self.text = []

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if tag == "html":
            self.lang = values.get("lang", "")
        elif tag == "main":
            self.main_count += 1
        elif tag == "h1":
            self.h1_count += 1
        elif tag == "article":
            self.in_article = True
        if re.fullmatch(r"h[1-6]", tag):
            self.headings.append(int(tag[1]))
        if "id" in values:
            self.ids.add(values["id"])
        if tag == "a" and "href" in values:
            self.hrefs.append(values["href"])
        if tag == "script" and "src" in values:
            self.scripts.append(values["src"])
        if tag == "link" and values.get("rel") == "stylesheet":
            self.styles.append(values.get("href", ""))
        if tag == "link" and values.get("rel") == "icon":
            self.icons.append(values.get("href", ""))
        if tag == "meta" and "name" in values:
            self.meta[values["name"]] = values.get("content", "")
        if tag == "body":
            self.body = values
        if values.get("aria-current") == "page":
            self.current_pages += 1
        if "tabindex" in values:
            try:
                if int(values["tabindex"]) > 0:
                    self.positive_tabindex.append(values["tabindex"])
            except ValueError:
                self.positive_tabindex.append(values["tabindex"])

    def handle_data(self, data):
        self.text.append(data)
        if self.in_article:
            self.article_text.append(data)

    def handle_endtag(self, tag):
        if tag == "article":
            self.in_article = False


def parse(path: Path) -> Document:
    document = Document()
    document.feed(path.read_text("utf-8"))
    return document


def html_pages():
    return (SITE / "index.html", *sorted((SITE / "en").rglob("index.html")),
            *sorted((SITE / "ja").rglob("index.html")))


def route_files(language: str):
    base = SITE / language
    return {"" if page.parent == base else page.parent.relative_to(base).as_posix(): page
            for page in base.rglob("index.html")}


def contrast_ratio(first: str, second: str) -> float:
    def luminance(color):
        channels = [int(color[index:index + 2], 16) / 255 for index in (1, 3, 5)]
        linear = [channel / 12.92 if channel <= 0.04045
                  else ((channel + 0.055) / 1.055) ** 2.4
                  for channel in channels]
        return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]

    lighter, darker = sorted((luminance(first), luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


class DocumentationSite(unittest.TestCase):
    def test_site_is_checked_in_html_css_and_typescript(self):
        self.assertFalse((SITE / "build.py").exists())
        self.assertFalse((SITE / "releases").exists())
        self.assertFalse((SITE / "_build").exists())
        for path in (
            SITE / "index.html", SITE / "en/index.html", SITE / "ja/index.html",
            SITE / "style.css", SITE / "src/site.ts", SITE / "assets/site.js",
            SITE / "src/playground.ts", SITE / "src/playground-worker.ts",
            SITE / "assets/playground.js", SITE / "assets/playground-worker.js",
            SITE / "assets/wasm/kakoi_playground.js",
            SITE / "assets/wasm/kakoi_playground_bg.wasm",
            ROOT / "package.json", ROOT / "tsconfig.site.json",
            ROOT / "vite.site.config.mts",
        ):
            self.assertTrue(path.is_file(), path)

    def test_languages_have_the_same_direct_routes(self):
        routes = [set(route_files(language)) for language in LANGUAGES]
        self.assertEqual(routes[0], routes[1])
        self.assertEqual(len(routes[0]), 27)
        for route in ("", "setup", "learn", "language", "tools", "diagnostics",
                      "playground",
                      "reference", "reference/language", "reference/compiler",
                      "reference/cli"):
            self.assertIn(route, routes[0])

    def test_preview_keeps_compiler_and_language_versions_independent(self):
        for page in html_pages():
            source = page.read_text("utf-8")
            document = parse(page)
            self.assertEqual(document.body.get("data-compiler-version"), "v0.6.0", page)
            self.assertEqual(document.body.get("data-language-edition"), "v0.4.0", page)
            self.assertEqual(document.body.get("data-publication"), "preview", page)
            language = "ja" if "/ja/" in page.as_posix() else "en"
            self.assertEqual(source.count(prepare_site.PREVIEW_BANNERS[language]), 1, page)

        for language, heading in (("en", "Kakoi language specification v0.4.0"),
                                  ("ja", "Kakoi 言語仕様 v0.4.0")):
            page = SITE / language / "reference/language/index.html"
            document = parse(page)
            self.assertEqual(document.body.get("data-language-edition"), "v0.4.0")
            self.assertIn(heading, " ".join(document.text))

    def test_release_staging_removes_only_the_current_preview_status(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "site"
            prepare_site.stage(SITE, output, "release")
            self.assertEqual((output / "install.sh").read_bytes(),
                             (SITE / "install.sh").read_bytes())
            self.assertEqual((output / "v0.3.0/install.sh").read_bytes(),
                             (SITE / "v0.3.0/install.sh").read_bytes())
            self.assertEqual((output / "v0.4.0/install.sh").read_bytes(),
                             (SITE / "v0.4.0/install.sh").read_bytes())
            self.assertEqual((output / "v0.5.0/install.sh").read_bytes(),
                             (SITE / "v0.5.0/install.sh").read_bytes())
            for original in html_pages():
                page = output / original.relative_to(SITE)
                source = page.read_text("utf-8")
                document = parse(page)
                self.assertEqual(document.body.get("data-publication"), "release", page)
                self.assertNotIn('class="preview"', source, page)
                self.assertIn('class="version-switcher"', source, page)
                previous = "/Kakoi/v0.3.0/ja/" if "/ja/" in page.as_posix() \
                    else "/Kakoi/v0.3.0/"
                self.assertIn(f'href="{previous}"', source, page)
                prior_v040 = "/Kakoi/v0.4.0/ja/" if "/ja/" in page.as_posix() \
                    else "/Kakoi/v0.4.0/"
                self.assertIn(f'href="{prior_v040}"', source, page)
                prior_v050 = "/Kakoi/v0.5.0/ja/" if "/ja/" in page.as_posix() \
                    else "/Kakoi/v0.5.0/"
                self.assertIn(f'href="{prior_v050}"', source, page)
                self.assertIn('aria-current="page">v0.6.0</span>', source, page)
            for version in ("v0.3.0", "v0.4.0", "v0.5.0"):
                archive = output / version / "en/index.html"
                self.assertEqual(archive.read_bytes(), (SITE / version / "en/index.html").read_bytes())

            current_archive = output / "v0.6.0"
            pages = sorted(current_archive.rglob("*.html"))
            self.assertEqual(len(pages), len(html_pages()))
            for asset in ("style.css", "install.sh", "favicon.svg",
                          "search-index.en.json", "search-index.ja.json",
                          "assets/site.js", "assets/playground.js",
                          "assets/playground-worker.js",
                          "assets/wasm/kakoi_playground.js",
                          "assets/wasm/kakoi_playground_bg.wasm"):
                self.assertTrue((current_archive / asset).is_file(), asset)
            for page in pages:
                document = parse(page)
                self.assertEqual(document.body.get("data-publication"), "release", page)
                self.assertEqual(document.body.get("data-compiler-version"), "v0.6.0", page)
                self.assertEqual(document.icons, ["/Kakoi/v0.6.0/favicon.svg"], page)
                original = SITE / page.relative_to(current_archive)
                for href in parse(original).hrefs:
                    if href.startswith("https://github.com/Saku0512/Kakoi/"):
                        self.assertIn(href, document.hrefs, (page, href))
                self.assertNotIn("https://github.com/Saku0512/Kakoi/v0.6.0/",
                                 page.read_text("utf-8"), page)
                for href in document.hrefs:
                    split = urlsplit(href)
                    if split.scheme or split.netloc or href.startswith(("mailto:", "tel:", "#")):
                        continue
                    if split.path in {"/Kakoi/v0.3.0/", "/Kakoi/v0.3.0/ja/",
                                      "/Kakoi/v0.4.0/", "/Kakoi/v0.4.0/ja/",
                                      "/Kakoi/v0.5.0/", "/Kakoi/v0.5.0/ja/"}:
                        continue
                    self.assertTrue(split.path.startswith("/Kakoi/v0.6.0/"), (page, href))
            setup = (current_archive / "en/setup/index.html").read_text("utf-8")
            self.assertIn("https://saku0512.github.io/Kakoi/v0.6.0/install.sh", setup)
            self.assertNotIn("https://saku0512.github.io/Kakoi/install.sh", setup)

    def test_published_v030_routes_remain_self_contained(self):
        archive = SITE / "v0.3.0"
        pages = sorted(archive.rglob("*.html"))
        self.assertEqual(len(pages), 19)
        for asset in ("style.css", "site.js", "install.sh",
                      "favicon.svg", "search-index.en.json", "search-index.ja.json"):
            self.assertTrue((archive / asset).is_file(), asset)
        parsed = {page: parse(page) for page in pages}
        for page, document in parsed.items():
            self.assertEqual(document.icons, ["/Kakoi/v0.3.0/favicon.svg"], page)
            for href in document.hrefs:
                split = urlsplit(href)
                if split.scheme or split.netloc or href.startswith(("mailto:", "tel:")):
                    continue
                if href.startswith("#"):
                    self.assertIn(unquote(href[1:]), document.ids, (page, href))
                    continue
                self.assertTrue(split.path.startswith("/Kakoi/v0.3.0/"), (page, href))
                relative = unquote(split.path.removeprefix("/Kakoi/v0.3.0/"))
                target = archive / relative
                if not target.suffix:
                    target /= "index.html"
                self.assertTrue(target.is_file(), (page, href, target))
                if split.fragment and target.suffix == ".html":
                    self.assertIn(unquote(split.fragment), parsed[target].ids, (page, href))

    def test_published_v040_routes_remain_self_contained(self):
        archive = SITE / "v0.4.0"
        pages = sorted(archive.rglob("*.html"))
        self.assertEqual(len(pages), 55)
        for asset in ("style.css", "install.sh", "favicon.svg",
                      "search-index.en.json", "search-index.ja.json",
                      "assets/site.js", "assets/playground.js",
                      "assets/playground-worker.js", "assets/wasm/kakoi_playground.js",
                      "assets/wasm/kakoi_playground_bg.wasm"):
            self.assertTrue((archive / asset).is_file(), asset)
        parsed = {page: parse(page) for page in pages}
        for page, document in parsed.items():
            self.assertEqual(document.body.get("data-compiler-version"), "v0.4.0", page)
            self.assertEqual(document.icons, ["/Kakoi/v0.4.0/favicon.svg"], page)
            self.assertNotIn("https://github.com/Saku0512/Kakoi/v0.4.0/",
                             page.read_text("utf-8"), page)
            for href in document.hrefs:
                split = urlsplit(href)
                if split.scheme or split.netloc or href.startswith(("mailto:", "tel:")):
                    continue
                if href.startswith("#"):
                    self.assertIn(unquote(href[1:]), document.ids, (page, href))
                    continue
                if split.path.startswith("/Kakoi/v0.3.0/"):
                    self.assertTrue((SITE / unquote(split.path.removeprefix("/Kakoi/"))).exists(),
                                    (page, href))
                    continue
                self.assertTrue(split.path.startswith("/Kakoi/v0.4.0/"), (page, href))
                target = archive / unquote(split.path.removeprefix("/Kakoi/v0.4.0/"))
                if not target.suffix:
                    target /= "index.html"
                self.assertTrue(target.is_file(), (page, href, target))
                if split.fragment and target.suffix == ".html":
                    self.assertIn(unquote(split.fragment), parsed[target].ids,
                                  (page, href, target))

    def test_published_v050_routes_remain_self_contained(self):
        archive = SITE / "v0.5.0"
        pages = sorted(archive.rglob("*.html"))
        self.assertEqual(len(pages), 55)
        for asset in ("style.css", "install.sh", "favicon.svg",
                      "search-index.en.json", "search-index.ja.json",
                      "assets/site.js", "assets/playground.js",
                      "assets/playground-worker.js", "assets/wasm/kakoi_playground.js",
                      "assets/wasm/kakoi_playground_bg.wasm"):
            self.assertTrue((archive / asset).is_file(), asset)
        parsed = {page: parse(page) for page in pages}
        for page, document in parsed.items():
            self.assertEqual(document.body.get("data-compiler-version"), "v0.5.0", page)
            self.assertEqual(document.icons, ["/Kakoi/v0.5.0/favicon.svg"], page)
            for href in document.hrefs:
                split = urlsplit(href)
                if split.scheme or split.netloc or href.startswith(("mailto:", "tel:")):
                    continue
                if href.startswith("#"):
                    self.assertIn(unquote(href[1:]), document.ids, (page, href))
                    continue
                if split.path.startswith(("/Kakoi/v0.3.0/", "/Kakoi/v0.4.0/")):
                    self.assertTrue((SITE / unquote(split.path.removeprefix("/Kakoi/"))).exists(),
                                    (page, href))
                    continue
                self.assertTrue(split.path.startswith("/Kakoi/v0.5.0/"), (page, href))
                target = archive / unquote(split.path.removeprefix("/Kakoi/v0.5.0/"))
                if not target.suffix:
                    target /= "index.html"
                self.assertTrue(target.is_file(), (page, href, target))
                if split.fragment and target.suffix == ".html":
                    self.assertIn(unquote(split.fragment), parsed[target].ids,
                                  (page, href, target))

    def test_every_page_has_a_valid_accessible_outline(self):
        for page in html_pages():
            document = parse(page)
            expected_language = "ja" if "/ja/" in page.as_posix() else "en"
            self.assertEqual(document.lang, expected_language, page)
            self.assertEqual(document.main_count, 1, page)
            self.assertEqual(document.h1_count, 1, page)
            self.assertTrue(document.headings, page)
            self.assertEqual(document.headings[0], 1, page)
            for previous, current in zip(document.headings, document.headings[1:]):
                self.assertLessEqual(current, previous + 1, page)
            self.assertFalse(document.positive_tabindex, page)
            self.assertEqual(document.meta.get("viewport"), "width=device-width, initial-scale=1")
            self.assertEqual(document.meta.get("text-scale"), "scale")
            self.assertEqual(document.styles, ["/Kakoi/style.css"])
            self.assertEqual(document.icons, ["/Kakoi/favicon.svg"])
            expected_scripts = ["/Kakoi/assets/site.js"]
            if "/playground/" in page.as_posix():
                expected_scripts.append("/Kakoi/assets/playground.js")
            self.assertEqual(document.scripts, expected_scripts)
            self.assertGreaterEqual(document.current_pages, 1, page)

    def test_playground_has_checked_in_webassembly_and_accessible_controls(self):
        wasm = SITE / "assets/wasm/kakoi_playground_bg.wasm"
        self.assertEqual(wasm.read_bytes()[:4], b"\0asm")
        for language in LANGUAGES:
            page = SITE / language / "playground/index.html"
            source = page.read_text("utf-8")
            document = parse(page)
            self.assertIn("playground-source", document.ids)
            self.assertIn("playground-output", document.ids)
            self.assertIn("playground-status", document.ids)
            self.assertIn('data-playground-worker="/Kakoi/assets/playground-worker.js"', source)
            self.assertIn('for="playground-source"', source)
            self.assertIn('type="submit"', source)
            self.assertIn('aria-live="polite"', source)
            self.assertNotIn('name="source"', source)
            self.assertNotIn('name="seed"', source)
        for page in html_pages():
            language = "ja" if "/ja/" in page.as_posix() else "en"
            self.assertIn(
                f'href="/Kakoi/{language}/playground/"',
                page.read_text("utf-8"),
                page,
            )

    def test_all_project_links_resolve_to_checked_in_files_and_anchors(self):
        parsed = {page: parse(page) for page in html_pages()}
        for page, document in parsed.items():
            for href in document.hrefs:
                split = urlsplit(href)
                if split.scheme or split.netloc or href.startswith(("mailto:", "#")):
                    if href.startswith("#") and href != "#":
                        self.assertIn(unquote(href[1:]), document.ids, (page, href))
                    continue
                self.assertTrue(split.path.startswith("/Kakoi/"), (page, href))
                relative = unquote(split.path.removeprefix("/Kakoi/"))
                target = SITE / relative
                if not target.suffix:
                    target /= "index.html"
                self.assertTrue(target.is_file(), (page, href, target))
                if split.fragment and target.suffix == ".html":
                    target_document = parsed.get(target) or parse(target)
                    self.assertIn(unquote(split.fragment), target_document.ids,
                                  (page, href, target))

    def test_repository_source_links_use_the_release_branch(self):
        prefixes = (
            "https://github.com/Saku0512/Kakoi/blob/v0.4.0/",
            "https://github.com/Saku0512/Kakoi/blob/v0.5.0/",
            "https://github.com/Saku0512/Kakoi/blob/release/v0.6.0/",
            "https://github.com/Saku0512/Kakoi/blob/v0.2.0/",
            "https://github.com/Saku0512/Kakoi/blob/v0.3.0/",
            "https://github.com/Saku0512/Kakoi/edit/release/v0.6.0/",
        )
        for page in html_pages():
            for href in parse(page).hrefs:
                if not href.startswith("https://github.com/Saku0512/Kakoi/"):
                    continue
                if "/blob/" not in href and "/edit/" not in href:
                    continue
                prefix = next((candidate for candidate in prefixes
                               if href.startswith(candidate)), None)
                self.assertIsNotNone(prefix, (page, href))
                target = ROOT / unquote(href.split("#", 1)[0].removeprefix(prefix))
                self.assertTrue(target.is_file(), (page, href, target))

    def test_complete_references_preserve_source_version_claims(self):
        articles = {}
        for route, source in (
            ("language", ROOT / "docs/language-specification.md"),
            ("compiler", ROOT / "docs/compiler.md"),
        ):
            document = parse(SITE / "en/reference" / route / "index.html")
            article = " ".join("".join(document.article_text).split())
            articles[route] = article
            source_text = re.sub(r"\]\([^)]+\)", "]", source.read_text("utf-8"))
            source_versions = re.findall(r"\bv\d+\.\d+\.\d+\b", source_text)
            article_versions = re.findall(r"\bv\d+\.\d+\.\d+\b", article)
            self.assertEqual(article_versions, source_versions, route)
        self.assertIn(
            "This edition fixes the language rules for v0.4.0.",
            articles["language"],
        )
        compiler = articles["compiler"]
        source_digest = hashlib.sha256((ROOT / "docs/compiler.md").read_bytes()).hexdigest()
        self.assertIn(
            f'data-source-sha256="{source_digest}"',
            (SITE / "en/reference/compiler/index.html").read_text("utf-8"),
        )
        for expected in (
            "The packaged prorated charge",
            "The booking batch combines",
            "signed and unsigned fixed-width integers",
            "Open character ranges are supported.",
        ):
            self.assertIn(expected, compiler)
        links = parse(SITE / "en/reference/compiler/index.html").hrefs
        self.assertIn("/Kakoi/ja/learn/", links)
        self.assertIn(
            "https://github.com/Saku0512/Kakoi/blob/release/v0.6.0/docs/compatibility.md",
            links,
        )

    def test_root_is_the_english_portal(self):
        root = parse(SITE / "index.html")
        english = parse(SITE / "en/index.html")
        for anchor in ("hero", "why-kakoi", "model-example", "choose-a-path",
                       "explore-kakoi"):
            self.assertIn(anchor, root.ids)
            self.assertIn(anchor, english.ids)
        source = (SITE / "index.html").read_text("utf-8")
        self.assertIn('href="/Kakoi/en/setup/"', source)
        self.assertIn('href="/Kakoi/ja/"', source)
        self.assertIn('class="button primary"', source)

    def test_book_contains_fifteen_chapters_in_order(self):
        for language in LANGUAGES:
            cover = (SITE / language / "learn/index.html").read_text("utf-8")
            positions = [cover.index(f'/Kakoi/{language}/learn/{route}/')
                         for route in BOOK_ROUTES]
            self.assertEqual(positions, sorted(positions), language)
            for current, following in zip(BOOK_ROUTES, BOOK_ROUTES[1:]):
                source = (SITE / language / "learn" / current / "index.html").read_text("utf-8")
                next_section = source.split('id="next"', 1)[1]
                self.assertIn(f'/Kakoi/{language}/learn/{following}/', next_section)

    def test_book_covers_the_language_model(self):
        vocabulary = (
            "int", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64",
            "float", "rational", "bool", "char", "string", "array&lt;T&gt;",
            "struct", "enum", "void", "strict", "clamp", "wrap", "bounce",
        )
        for language in LANGUAGES:
            combined = "\n".join(
                (SITE / language / "learn" / route / "index.html").read_text("utf-8")
                for route in BOOK_ROUTES
            )
            for term in vocabulary:
                self.assertIn(term, combined, (language, term))

    def test_search_indexes_point_at_static_routes(self):
        for language in LANGUAGES:
            entries = json.loads((SITE / f"search-index.{language}.json").read_text("utf-8"))
            self.assertEqual(entries, build_search_index.build(language))
            self.assertGreater(len(entries), 50)
            for entry in entries:
                self.assertTrue(entry["title"])
                self.assertTrue(entry["text"])
                self.assertTrue(entry["url"].startswith(f"/Kakoi/{language}/"))
                path = urlsplit(entry["url"]).path.removeprefix("/Kakoi/")
                target = SITE / unquote(path) / "index.html"
                self.assertTrue(target.is_file(), entry["url"])
                fragment = urlsplit(entry["url"]).fragment
                if fragment:
                    self.assertIn(unquote(fragment), parse(target).ids, entry["url"])

    def test_playground_byte_spans_select_unicode_source(self):
        script = """import { readFileSync } from 'node:fs';
globalThis.document = { querySelector: () => null, body: { dataset: {} } };
const source = readFileSync(process.argv[1]);
const module = await import('data:text/javascript;base64,' + source.toString('base64'));
const text = 'fn main(){print("海🐚",bad);}';
const start = new TextEncoder().encode(text.slice(0, text.indexOf('bad'))).length;
const selected = module.selectionForByteSpan(text, { start, end: start + 3 });
if (text.slice(selected.start, selected.end) !== 'bad') process.exit(1);
"""
        result = subprocess.run(
            ["node", "--input-type=module", "-e", script, str(SITE / "assets/playground.js")],
            capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_documented_cli_commands_match_the_binary(self):
        compiler = ROOT / "target/debug/kakoi"
        self.assertTrue(compiler.is_file(), "build kakoi-cli before documentation tests")
        help_text = subprocess.run(
            [str(compiler), "--help"], check=True, capture_output=True, text=True,
        ).stdout
        inventory = set(re.findall(r"(?:^Usage: kakoi |\| )([a-z][a-z-]+)", help_text))
        for language in LANGUAGES:
            text = " ".join("".join(parse(path).text) for path in (
                SITE / language / "tools/index.html",
                SITE / language / "learn/next-steps/index.html",
            ))
            documented = set(re.findall(r"\bkakoi\s+([a-z][a-z-]+)", text))
            self.assertLessEqual(documented, inventory, (language, documented - inventory))
            self.assertIn("sh scripts/check.sh", text)

    def test_documented_programs_run_with_the_local_compiler(self):
        compiler = ROOT / "target/debug/kakoi"
        self.assertTrue(compiler.is_file(), "build kakoi-cli before documentation tests")
        site_walkthrough.verify(ROOT, compiler)

    def test_typescript_is_strict_and_current(self):
        result = subprocess.run(
            ["npm", "run", "check:site"], cwd=ROOT, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        script = (SITE / "src/site.ts").read_text("utf-8")
        self.assertIn("interface SearchEntry", script)
        self.assertIn('aria-live", "polite', script)

    def test_vite_development_server_uses_site_sources(self):
        package = json.loads((ROOT / "package.json").read_text("utf-8"))
        self.assertEqual(
            package["scripts"]["dev:site"],
            "vite --config vite.site.config.mts",
        )
        config = (ROOT / "vite.site.config.mts").read_text("utf-8")
        self.assertIn('root: "site"', config)
        self.assertIn('base: "/Kakoi/"', config)
        self.assertIn('const developmentEntry = "/src/site.ts"', config)
        self.assertIn("developmentHtml(html)", config)
        self.assertIn('type: "full-reload"', config)
        self.assertIn("watch: null", config)

    def test_brand_and_focus_colors_meet_contrast_thresholds(self):
        css = (SITE / "style.css").read_text("utf-8")
        colors = dict(re.findall(r"(--[\w-]+):\s*(#[0-9a-fA-F]{6})", css))
        self.assertGreaterEqual(contrast_ratio(colors["--shell"], "#ffffff"), 4.5)
        self.assertGreaterEqual(
            contrast_ratio(colors["--code-text"], colors["--code-bg"]), 4.5,
        )
        self.assertGreaterEqual(contrast_ratio(colors["--focus"], colors["--ink"]), 3.0)
        self.assertGreaterEqual(contrast_ratio(colors["--focus-outer"], "#ffffff"), 3.0)
        self.assertIn("prefers-reduced-motion", css)
        self.assertIn("forced-colors", css)


if __name__ == "__main__":
    unittest.main()
