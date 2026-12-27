"""Integration checks for the bilingual, nested GitHub Pages output."""

from pathlib import Path
from html.parser import HTMLParser
import json
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "site"))
import build


def commands(source, language):
    return re.findall(r"```" + language + r"\n(.*?)\n```", source, re.S)


def contrast_ratio(first, second):
    def luminance(color):
        channels = [int(color[index:index + 2], 16) / 255
                    for index in (1, 3, 5)]
        linear = [channel / 12.92 if channel <= 0.04045
                  else ((channel + 0.055) / 1.055) ** 2.4
                  for channel in channels]
        return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]

    lighter, darker = sorted((luminance(first), luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


class DocumentOutline(HTMLParser):
    def __init__(self):
        super().__init__()
        self.lang = ""
        self.in_title = False
        self.title = []
        self.main_count = 0
        self.heading_levels = []
        self.image_alts = []
        self.nav_labels = []
        self.skip_links = 0
        self.current_count = 0
        self.positive_tabindex = []

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if tag == "html":
            self.lang = values.get("lang", "")
        elif tag == "title":
            self.in_title = True
        elif tag == "main":
            self.main_count += 1
        elif tag in ("h1", "h2", "h3", "h4", "h5", "h6"):
            self.heading_levels.append(int(tag[1]))
        elif tag == "img":
            self.image_alts.append(values.get("alt"))
        elif tag == "nav":
            self.nav_labels.append(values.get("aria-label", ""))
        elif tag == "a" and "skip" in values.get("class", "").split():
            if values.get("href") == "#content":
                self.skip_links += 1
        if values.get("aria-current") == "page":
            self.current_count += 1
        if "tabindex" in values:
            try:
                if int(values["tabindex"]) > 0:
                    self.positive_tabindex.append(values["tabindex"])
            except ValueError:
                self.positive_tabindex.append(values["tabindex"])

    def handle_endtag(self, tag):
        if tag == "title":
            self.in_title = False

    def handle_data(self, data):
        if self.in_title:
            self.title.append(data)


class DocumentationSite(unittest.TestCase):
    def test_root_is_the_english_home_without_a_language_gate(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            root = (output / "index.html").read_text("utf-8")
            self.assertIn('<html lang="en">', root)
            self.assertIn('<body class="page-home"', root)
            self.assertIn('href="/Kakoi/en/setup/"', root)
            self.assertIn('href="/Kakoi/en/reference/language/"', root)
            self.assertIn('placeholder="Search documentation"', root)
            self.assertNotIn("Choose a language", root)
            self.assertNotIn("言語を選択", root)

    def test_homepage_is_a_portal_not_a_document_chapter(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            stable_ids = ("hero", "why-kakoi", "model-example", "choose-a-path",
                          "explore-kakoi")
            for lang in build.LANGUAGES:
                html = (output / lang / "index.html").read_text("utf-8")
                self.assertNotIn('class="chapters"', html)
                self.assertNotIn('class="outline"', html)
                self.assertEqual(html.count("<h1"), 1)
                for anchor in stable_ids:
                    self.assertIn(f'id="{anchor}"', html, (lang, anchor))
                self.assertIn('class="button primary"', html)
                self.assertIn(f'href="/Kakoi/{lang}/setup/"', html)
                self.assertIn('class="button secondary"', html)
                self.assertIn(f'href="/Kakoi/{lang}/learn/"', html)
                self.assertIn('class="version-link"', html)
                why = re.search(r'<section class="why-kakoi".*?</section>', html, re.S)
                self.assertIsNotNone(why, lang)
                self.assertEqual(why.group(0).count('<article class="why-item">'), 3)
                self.assertIn("int[0..23] =&gt; wrap", html)
                paths = re.search(r'<section class="path-grid".*?</section>', html, re.S)
                self.assertIsNotNone(paths, lang)
                self.assertEqual(paths.group(0).count('<article class="path-item">'), 4)
                self.assertIn('class="explore-grid"', html)
                self.assertIn('class="portal-footer"', html)

    def test_homepage_first_program_link_starts_the_authored_book_sequence(self):
        for lang in build.LANGUAGES:
            source = build.page_source(build.CONTENT, lang, "").read_text("utf-8")
            self.assertIn(
                f"](/Kakoi/{lang}/learn/getting-started/#first-program)", source,
            )
            self.assertNotIn(f"](/Kakoi/{lang}/learn/clock/)", source)

    def test_learn_is_a_book_with_grouped_navigation(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            chapter_routes = ("learn", "learn/getting-started", "learn/reservation")
            book_labels = {"en": "Kakoi Book chapters", "ja": "Kakoi Book の章"}
            for lang in build.LANGUAGES:
                for route in chapter_routes:
                    html = (output / lang / route / "index.html").read_text("utf-8")
                    self.assertIn('class="book-layout"', html, (lang, route))
                    match = re.search(
                        rf'<nav class="book-nav" aria-label="{book_labels[lang]}">(.*?)</nav>',
                        html, re.S,
                    )
                    self.assertIsNotNone(match, (lang, route))
                    navigation = match.group(1)
                    self.assertIn('class="book-part"', navigation)
                    self.assertEqual(navigation.count('aria-current="page"'), 1,
                                     (lang, route))
                    self.assertNotIn(f'/Kakoi/{lang}/learn/clock/', navigation)
                    self.assertIn('class="book-content"', html)
                    self.assertIn('class="book-outline"', html)

                getting_started = (
                    output / lang / "learn/getting-started/index.html"
                ).read_text("utf-8")
                reservation = (
                    output / lang / "learn/reservation/index.html"
                ).read_text("utf-8")
                for html in (getting_started, reservation):
                    neighbors = re.search(
                        r'<nav class="neighbors".*?</nav>', html, re.S,
                    )
                    self.assertIsNotNone(neighbors, lang)
                    self.assertNotIn(f'/Kakoi/{lang}/learn/clock/', neighbors.group(0))

    def test_clock_route_remains_a_useful_compatibility_page(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for prefix in (Path(), Path("v0.3.0")):
                url_prefix = "/Kakoi/v0.3.0/" if prefix.parts else "/Kakoi/"
                for lang in build.LANGUAGES:
                    html = (
                        output / prefix / lang / "learn/clock/index.html"
                    ).read_text("utf-8")
                    self.assertIn(
                        f'href="{url_prefix}{lang}/learn/getting-started/#first-program"',
                        html,
                    )
                    self.assertIn('id="source"', html)
                    self.assertIn('id="expected-result"', html)
                    navigation = re.search(
                        r'<nav class="book-nav".*?</nav>', html, re.S,
                    )
                    self.assertIsNotNone(navigation, (prefix, lang))
                    self.assertNotIn(f'/{lang}/learn/clock/', navigation.group(0))

    def test_book_foundations_cover_every_primitive_type(self):
        routes = (
            "learn/philosophy",
            "learn/getting-started",
            "learn/bindings-and-values",
            "learn/types",
            "learn/numbers",
            "learn/bool-char-string",
        )
        vocabulary = (
            "int", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64",
            "float", "rational", "bool", "char", "string", "array<T>", "struct",
            "enum", "void",
        )
        for route in routes:
            self.assertIn(route, build.routes())
        for lang in build.LANGUAGES:
            sources = [
                build.page_source(build.CONTENT, lang, route).read_text("utf-8")
                for route in routes
            ]
            combined = "\n".join(sources)
            for name in vocabulary:
                self.assertIn(name, combined, (lang, name))
            absence = (
                "only the absence of a function result" if lang == "en"
                else "関数の結果がないことだけ"
            )
            self.assertIn(absence, combined)

    def test_authored_next_links_follow_the_registered_book_order(self):
        chapters = build.book_pages()[1:]
        for lang in build.LANGUAGES:
            for current, following in zip(chapters, chapters[1:]):
                source = build.page_source(
                    build.CONTENT, lang, current.route,
                ).read_text("utf-8")
                section = re.search(
                    r"^## .* \{#next\}\s*$\n(.*?)(?=^## |\Z)",
                    source,
                    re.M | re.S,
                )
                self.assertIsNotNone(section, (lang, current.route))
                links = re.findall(
                    rf"\]\((/Kakoi/{lang}/learn/[^)#]+/)(?:#[^)]*)?\)",
                    section.group(1),
                )
                self.assertTrue(links, (lang, current.route))
                self.assertEqual(
                    links[0], f"/Kakoi/{lang}/{following.route}/",
                    (lang, current.route),
                )

    def test_book_chapter_contracts(self):
        routes = (
            "learn/philosophy",
            "learn/getting-started",
            "learn/bindings-and-values",
            "learn/types",
            "learn/numbers",
            "learn/bool-char-string",
            "learn/arrays-records-enums",
            "learn/named-types",
            "learn/constraints",
            "learn/boundary-behavior",
            "learn/control-flow",
            "learn/sets-and-sampling",
            "learn/diagnostics",
            "learn/reservation",
            "learn/next-steps",
        )
        required_ids = {
            "learning-objective", "common-mistake", "exercise", "next", "reference",
        }
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for route in routes:
                anchors = {}
                for lang in build.LANGUAGES:
                    source = build.page_source(build.CONTENT, lang, route).read_text("utf-8")
                    anchors[lang] = set(re.findall(
                        r"^#{2,3} .*?\{#([a-z0-9-]+)\}\s*$", source, re.M,
                    ))
                    self.assertTrue(required_ids.issubset(anchors[lang]),
                                    (lang, route, anchors[lang]))
                    self.assertRegex(source, r"```(?:kakoi|text)\n", (lang, route))
                    self.assertRegex(
                        source,
                        rf"\]\(/Kakoi/{lang}/reference/language/#[a-z0-9-]+\)",
                    )
                    html = (output / lang / route / "index.html").read_text("utf-8")
                    self.assertEqual(html.count("<h1"), 1, (lang, route))
                    for anchor in required_ids:
                        self.assertIn(f'id="{anchor}"', html, (lang, route, anchor))
                self.assertEqual(anchors["en"], anchors["ja"], route)

    def test_book_models_constrained_domains(self):
        routes = (
            "learn/arrays-records-enums",
            "learn/named-types",
            "learn/constraints",
            "learn/boundary-behavior",
        )
        concepts = {
            "en": (
                "literal inference", "component invariance", "struct field identity",
                "enum variants", "@weight", "nominal conversion", "base",
                "open and half-open", "step", "alternatives", "where",
                "membership", "narrowing",
            ),
            "ja": (
                "リテラル推論", "部品型の不変性", "struct フィールドの同一性",
                "enum のバリアント", "@weight", "名前付き変換", "base",
                "開区間と半開区間", "step", "選択肢", "where", "所属判定", "絞り込み",
            ),
        }
        actions = ("strict", "clamp", "wrap", "bounce", "random", "respawn", "die")
        for route in routes:
            self.assertIn(route, build.routes())
            self.assertEqual(build.page_for(route).book_part, "model")
        for lang in build.LANGUAGES:
            pages = {
                route: build.page_source(build.CONTENT, lang, route).read_text("utf-8")
                for route in routes
            }
            combined = "\n".join(pages.values())
            for concept in concepts[lang]:
                self.assertIn(concept, combined, (lang, concept))
            for action in actions:
                self.assertIn(f"`{action}`", pages["learn/boundary-behavior"],
                              (lang, action))
            safety_rule = (
                "A boundary policy never enlarges the stored domain."
                if lang == "en"
                else "境界ポリシーは保存される領域を決して広げません。"
            )
            boundary = pages["learn/boundary-behavior"]
            self.assertIn(safety_rule, boundary)
            self.assertIn("float", boundary)
            self.assertIn("NaN", boundary)
            self.assertIn(
                f"](/Kakoi/{lang}/reference/language/#boundary-behavior)", boundary,
            )

    def test_book_has_the_approved_fifteen_chapters_in_order(self):
        expected = (
            "learn/philosophy",
            "learn/getting-started",
            "learn/bindings-and-values",
            "learn/types",
            "learn/numbers",
            "learn/bool-char-string",
            "learn/arrays-records-enums",
            "learn/named-types",
            "learn/constraints",
            "learn/boundary-behavior",
            "learn/control-flow",
            "learn/sets-and-sampling",
            "learn/diagnostics",
            "learn/reservation",
            "learn/next-steps",
        )
        self.assertEqual(tuple(page.route for page in build.book_pages()[1:]), expected)
        required = (
            "&&", "||", "for", "return", "RecursionLimit",
            "union", "intersection", "difference", "::min", "::max", "::size",
            "?T", "n?T", "--seed", "@weight",
            "ConstraintViolation", "MissingEvidence", "WrongType", "ResourceLimit",
            "Reservation", "reference/language", "reference/compiler", "reference/cli",
        )
        for lang in build.LANGUAGES:
            combined = "\n".join(
                build.page_source(build.CONTENT, lang, route).read_text("utf-8")
                for route in expected
            )
            for concept in required:
                self.assertIn(concept, combined, (lang, concept))
            short_circuit = "short-circuit" if lang == "en" else "短絡評価"
            finite_loops = "finite loops" if lang == "en" else "有限ループ"
            self.assertIn(short_circuit, combined)
            self.assertIn(finite_loops, combined)

    def test_reservation_route_remains_in_the_book(self):
        accepted = build.ROOT / "examples" / "reservation.koi"
        rejected = build.ROOT / "examples" / "rejected" / "reservation-reversed.koi"
        self.assertTrue(accepted.is_file())
        self.assertTrue(rejected.is_file())
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for prefix in (Path(), Path("v0.3.0")):
                url_prefix = "/Kakoi/v0.3.0/" if prefix.parts else "/Kakoi/"
                for lang in build.LANGUAGES:
                    html = (
                        output / prefix / lang / "learn/reservation/index.html"
                    ).read_text("utf-8")
                    for anchor in (
                        "start-from-clock", "model-a-reservation",
                        "correct-an-interval", "verification-boundary",
                    ):
                        self.assertIn(f'id="{anchor}"', html, (prefix, lang, anchor))
                    self.assertIn("examples/reservation.koi", html)
                    self.assertIn("examples/rejected/reservation-reversed.koi", html)
                    navigation = re.search(
                        r'<nav class="book-nav".*?</nav>', html, re.S,
                    ).group(0)
                    reservation_url = f'{url_prefix}{lang}/learn/reservation/'
                    self.assertEqual(navigation.count(f'href="{reservation_url}"'), 1)
                    neighbors = re.search(
                        r'<nav class="neighbors".*?</nav>', html, re.S,
                    ).group(0)
                    self.assertIn(f'{url_prefix}{lang}/learn/diagnostics/', neighbors)
                    self.assertIn(f'{url_prefix}{lang}/learn/next-steps/', neighbors)

    def test_language_tools_and_reference_are_distinct_portal_destinations(self):
        for lang in build.LANGUAGES:
            language = (build.CONTENT / lang / "language.md").read_text("utf-8")
            tools = (build.CONTENT / lang / "tools.md").read_text("utf-8")
            reference = (build.CONTENT / lang / "reference.md").read_text("utf-8")

            for route in (
                "learn/philosophy", "learn/types", "learn/constraints",
                "learn/boundary-behavior", "learn/control-flow", "learn/next-steps",
            ):
                self.assertIn(f"](/Kakoi/{lang}/{route}/)", language, (lang, route))
            for anchor in (
                "types-and-constraints", "static-checking", "boundary-behavior",
                "conformance-and-limits",
            ):
                self.assertIn(
                    f"](/Kakoi/{lang}/reference/language/#{anchor})", language,
                    (lang, anchor),
                )
            for command in (
                "kakoi check", "kakoi run --interpret", "kakoi build", "kakoi fmt",
                "kakoi repl", "kakoi explain", "kakoi doctor",
            ):
                self.assertIn(f"`{command}`", tools, (lang, command))
            self.assertIn(f"](/Kakoi/{lang}/reference/cli/", tools)
            self.assertIn(f"](/Kakoi/{lang}/reference/compiler/", tools)

            for route in (
                "reference/language", "reference/compiler", "reference/cli", "diagnostics",
            ):
                self.assertIn(f"](/Kakoi/{lang}/{route}/", reference, (lang, route))
            for overview in (language, tools, reference):
                self.assertNotIn("```ebnf", overview)
                self.assertLess(len(overview), 12000)

    def test_portal_footer_has_project_and_policy_links(self):
        link_names = {
            "en": (
                "Documentation", "Repository", "Releases", "Contribute",
                "Security", "License", "日本語", "Edit this page",
            ),
            "ja": (
                "ドキュメント", "リポジトリ", "リリース", "コントリビュート",
                "セキュリティ", "ライセンス", "English", "このページを編集",
            ),
        }
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for lang in build.LANGUAGES:
                for page in build.PAGES:
                    html = (output / lang / page.route / "index.html").read_text("utf-8")
                    footer = re.search(
                        r'<footer class="portal-footer">.*?</footer>', html, re.S,
                    )
                    self.assertIsNotNone(footer, (lang, page.route))
                    markup = footer.group(0)
                    for name in link_names[lang]:
                        self.assertIn(f">{name}</a>", markup, (lang, page.route, name))
                    for target in (
                        "https://github.com/Saku0512/Kakoi",
                        "https://github.com/Saku0512/Kakoi/releases",
                        "CONTRIBUTING.md", "SECURITY.md", "LICENSE",
                    ):
                        self.assertIn(target, markup, (lang, page.route, target))
                    other = "ja" if lang == "en" else "en"
                    self.assertIn(
                        f'hreflang="{other}" href="/Kakoi/{other}/'
                        f'{page.route + "/" if page.route else ""}"', markup,
                    )

    def test_styles_define_kakoi_tokens_and_accessibility_fallbacks(self):
        css = (build.ROOT / "site" / "style.css").read_text("utf-8")
        for token in ("--ink", "--shell", "--ocean", "--sand", "--foam"):
            self.assertIn(f"{token}:", css)
        self.assertIn("clamp(", css)
        self.assertIn("prefers-reduced-motion", css)
        self.assertIn("forced-colors", css)
        self.assertNotIn("@import", css)
        self.assertNotRegex(css, r"url\(['\"]?https?://")

    def test_brand_and_focus_colors_meet_contrast_thresholds(self):
        css = (build.ROOT / "site" / "style.css").read_text("utf-8")
        colors = dict(re.findall(r"(--[\w-]+):\s*(#[0-9a-fA-F]{6})", css))
        self.assertGreaterEqual(contrast_ratio(colors["--shell"], "#ffffff"), 4.5)
        self.assertGreaterEqual(
            contrast_ratio(colors["--focus"], colors["--ink"]), 3.0,
        )
        self.assertGreaterEqual(
            contrast_ratio(colors["--focus-outer"], "#ffffff"), 3.0,
        )
        self.assertGreaterEqual(
            contrast_ratio(colors["--focus-outer"], colors["--sand"]), 3.0,
        )
        self.assertIn("box-shadow: 0 0 0 6px var(--focus-outer)", css)

    def test_documented_top_level_commands_match_the_cli_inventory(self):
        result = subprocess.run(
            [str(build.ROOT / "target" / "debug" / "kakoi"), "--help"],
            cwd=build.ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        inventory = set(re.findall(
            r"(?:^Usage: kakoi |\| )([a-z][a-z-]+)", result.stdout,
        ))
        self.assertEqual(
            inventory,
            {"check", "explain", "fmt", "repl", "build", "run", "doctor"},
        )
        for lang in build.LANGUAGES:
            sources = [
                build.page_source(build.CONTENT, lang, route).read_text("utf-8")
                for route in ("tools", "learn/next-steps")
            ]
            documented = set(re.findall(
                r"\bkakoi\s+([a-z][a-z-]+)", "\n".join(sources),
            ))
            self.assertLessEqual(documented, inventory, (lang, documented - inventory))
            self.assertIn("sh scripts/check.sh", sources[0])

    def test_pages_use_the_kakoi_mark_as_favicon_and_brand(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            self.assertEqual(
                (output / "favicon.svg").read_bytes(),
                (build.ROOT / "assets" / "kakoi.svg").read_bytes(),
            )
            for page in (output / "index.html", output / "en" / "index.html"):
                html = page.read_text("utf-8")
                self.assertIn('<link rel="icon" href="/Kakoi/favicon.svg" type="image/svg+xml">', html)
                self.assertIn('<img src="/Kakoi/favicon.svg" alt=""', html)

    def test_complete_language_and_compiler_references_are_site_routes(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            reference = (output / "en" / "reference" / "index.html").read_text("utf-8")
            self.assertIn('href="/Kakoi/en/reference/language/"', reference)
            self.assertIn('href="/Kakoi/en/reference/compiler/"', reference)
            self.assertNotIn("/blob/release/v0.3.0/docs/language-specification.md", reference)
            self.assertNotIn("/blob/release/v0.3.0/docs/compiler.md", reference)

            language = (output / "en" / "reference" / "language" / "index.html").read_text("utf-8")
            for anchor in (
                "programs-and-expressions",
                "types-and-constraints",
                "static-checking",
                "boundary-behavior",
                "sets-and-sampling",
                "extensions",
                "conformance-and-limits",
            ):
                self.assertIn(f'id="{anchor}"', language)
            self.assertIn("typeSpec", language)
            self.assertIn("assignment", language)

            compiler = (output / "en" / "reference" / "compiler" / "index.html").read_text("utf-8")
            self.assertIn('id="install-from-source"', compiler)
            self.assertIn('id="results-and-limits"', compiler)
            self.assertIn("kakoi check", compiler)

    def test_qualified_release_becomes_default_without_preview_banners(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/", published_version="v0.3.0")
            root = (output / "index.html").read_text("utf-8")
            self.assertIn('<html lang="en">', root)
            self.assertIn('data-compiler-version="v0.3.0"', root)
            self.assertIn('href="/Kakoi/en/reference/language/"', root)
            self.assertNotIn('class="preview"', root)
            for prefix in (Path(), Path("v0.3.0")):
                for lang in build.LANGUAGES:
                    page = (output / prefix / lang / "index.html").read_text("utf-8")
                    self.assertNotIn('<p class="preview"', page)

    def test_qualified_release_rejects_unknown_version(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "undocumented compiler release"):
                build.build(Path(tmp), "/Kakoi/", published_version="v9.9.9")

    def test_qualified_release_contains_no_stale_development_claims(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/", published_version="v0.3.0")
            rendered = "\n".join(
                (output / lang / page / "index.html").read_text("utf-8")
                for lang in build.LANGUAGES
                for page in ("", "setup")
            )
            for stale in (
                "compiler v0.3.0 is still in development",
                "This is a development preview",
                "Once v0.3.0 is published",
                "コンパイラのリリースは開発中",
                "このサイトは開発プレビューです",
                "v0.3.0 の公開後",
            ):
                self.assertNotIn(stale, rendered)

    def test_qualified_release_requires_matching_compiler(self):
        with tempfile.TemporaryDirectory() as tmp:
            compiler = Path(tmp) / "kakoi"
            compiler.write_text(
                "#!/bin/sh\nprintf '%s\\n' 'kakoi 0.3.0 | Kakoi 0.3.0 (partial core)'\n",
                encoding="utf-8",
            )
            compiler.chmod(0o755)
            build.qualify_compiler(compiler, "v0.3.0")
            with self.assertRaisesRegex(ValueError, "reports 0.3.0, expected 0.4.0"):
                build.qualify_compiler(compiler, "v0.4.0")

    def test_published_version_stays_qualified_when_next_preview_becomes_default(self):
        release = {"content": build.CONTENT, "edition": "v0.3.0", "preview": True}
        releases = {"v0.3.0": release, "v0.4.0": release}
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(build, "COMPILER_VERSION", "v0.4.0"), \
                patch.object(build, "PUBLISHED_COMPILER_VERSION", "v0.3.0"), \
                patch.object(build, "DOCUMENTED_RELEASES", releases), \
                patch.object(build, "DOCUMENTED_VERSIONS", tuple(releases)):
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            published = (output / "v0.3.0/en/index.html").read_text("utf-8")
            preview = (output / "v0.4.0/en/index.html").read_text("utf-8")
            self.assertNotIn('<p class="preview"', published)
            self.assertIn('<p class="preview"', preview)
            self.assertIn("compiler v0.4.0 is not released", preview)

    def test_languages_and_nested_routes(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            self.assertEqual((output / "install.sh").read_bytes(),
                             (build.ROOT / "site" / "install.sh").read_bytes())
            root = (output / "index.html").read_text("utf-8")
            self.assertIn('Development preview · compiler v0.3.0 is not released', root)
            self.assertIn('href="/Kakoi/en/reference/language/"', root)
            self.assertNotIn('Choose a language', root)
            for lang, other in (("en", "ja"), ("ja", "en")):
                for page in build.routes():
                    html = (output / lang / page / "index.html").read_text("utf-8")
                    self.assertIn(f'<html lang="{lang}">', html)
                    self.assertIn(f'hreflang="{other}" href="/Kakoi/{other}/{page + "/" if page else ""}"', html)
                    self.assertIn('href="#content"', html)
                    self.assertIn('aria-current="page"', html)
                    self.assertIn('href="/Kakoi/style.css"', html)
                    source = build.page_source(build.CONTENT, lang, page)
                    edit_path = source.relative_to(build.ROOT).as_posix()
                    self.assertIn(f'/edit/release/v0.3.0/{edit_path}', html)
                    status = build.TEXT[lang]["preview"].format(version="v0.3.0")
                    self.assertIn(f'<p class="preview" role="status">{status}</p>', html)

    def test_release_urls_preserve_unversioned_preview_links(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for lang in build.LANGUAGES:
                for page in build.routes():
                    relative = Path(lang) / page / "index.html"
                    current = (output / relative).read_text("utf-8")
                    release = (output / "v0.3.0" / relative).read_text("utf-8")
                    self.assertIn('data-compiler-version="v0.3.0"', release)
                    self.assertIn('data-language-edition="v0.3.0"', release)
                    expected = current.replace('href="/Kakoi/', 'href="/Kakoi/v0.3.0/')
                    expected = expected.replace('src="/Kakoi/', 'src="/Kakoi/v0.3.0/')
                    expected = expected.replace(
                        'data-search-index="/Kakoi/',
                        'data-search-index="/Kakoi/v0.3.0/',
                    )
                    self.assertEqual(expected, release)

    def test_search_indexes_topics_and_diagnostic_codes_per_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for prefix in (Path(), Path("v0.3.0")):
                for lang in build.LANGUAGES:
                    index = json.loads(
                        (output / prefix / f"search-index.{lang}.json").read_text("utf-8")
                    )
                    self.assertTrue(index)
                    for query, suffix in (
                        ("ConstraintViolation", f"/{lang}/diagnostics/#constraint-violation"),
                        ("where", f"/{lang}/language/#where-predicates"),
                    ):
                        matches = [entry for entry in index
                                   if query.casefold() in entry["text"].casefold()]
                        self.assertTrue(matches, (lang, query))
                        self.assertTrue(any(entry["url"].endswith(suffix) for entry in matches),
                                        (lang, query, matches))

    def test_stable_headings_outline_and_search_controls(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            expected = {
                "language": ("records", "enums", "character-sets", "patterns",
                             "where-predicates", "compiler-limits"),
                "diagnostics": ("constraint-violation", "wrong-type", "resource-limit"),
            }
            for lang in build.LANGUAGES:
                for page, anchors in expected.items():
                    html = (output / "v0.3.0" / lang / page / "index.html").read_text("utf-8")
                    self.assertIn('role="search"', html)
                    self.assertIn(f'data-search-index="/Kakoi/v0.3.0/search-index.{lang}.json"', html)
                    compiler, edition = (("Compiler", "Language edition") if lang == "en"
                                         else ("コンパイラ", "言語エディション"))
                    self.assertIn(f'>{compiler}: v0.3.0<', html)
                    self.assertIn(f'>{edition}: v0.3.0<', html)
                    for anchor in anchors:
                        self.assertIn(f'id="{anchor}"', html)
                        self.assertIn(f'href="#{anchor}"', html)

    def test_all_routes_have_matching_translations(self):
        self.assertIn("learn/reservation", build.routes())
        self.assertIn("language", build.routes())
        self.assertIn("diagnostics", build.routes())
        for page in build.routes():
            targets = []
            for lang in build.LANGUAGES:
                source = build.page_source(build.CONTENT, lang, page)
                self.assertTrue(source.is_file())
                links = set(re.findall(r"\]\((/Kakoi/[^)]*)\)", source.read_text("utf-8")))
                targets.append({link.replace(f"/{lang}/", "/LANGUAGE/") for link in links})
            if page not in ("", "reference/language", "reference/compiler"):
                self.assertEqual(targets[0], targets[1], page)

    def test_page_registry_has_unique_routes_and_explicit_layouts(self):
        self.assertTrue(build.PAGES)
        self.assertTrue(all(isinstance(page, build.Page) for page in build.PAGES))
        registered = build.routes()
        self.assertEqual(len(registered), len(set(registered)))
        self.assertEqual(registered, tuple(page.route for page in build.PAGES))
        self.assertEqual(build.page_for("learn").layout, "book")
        self.assertEqual(build.page_for("").layout, "home")
        self.assertEqual(build.page_for("reference").layout, "docs")
        for page in build.PAGES:
            self.assertTrue(page.en_label, page.route)
            self.assertTrue(page.ja_label, page.route)
            self.assertIn(page.section, {"home", "install", "learn", "language",
                                         "tools", "reference"})
            self.assertIn(page.layout, {"home", "book", "docs"})
            for lang in build.LANGUAGES:
                self.assertTrue(build.label(page, lang))
                self.assertTrue(build.page_source(build.CONTENT, lang, page.route).is_file())

    def test_every_internal_url_stays_inside_requested_base(self):
        for base in ("/Kakoi/", "/"):
            with self.subTest(base=base), tempfile.TemporaryDirectory() as tmp:
                output = Path(tmp)
                build.build(output, base)
                for page in output.rglob("*.html"):
                    parser = build.Links()
                    parser.feed(page.read_text("utf-8"))
                    for link in parser.links:
                        if link.startswith(("#", "https://", "http://", "mailto:", "tel:")):
                            continue
                        self.assertTrue(link.startswith(base), (base, page, link))
                for relative in ("index.html", "en/learn/clock/index.html",
                                 "ja/reference/language/index.html"):
                    self.assertTrue((output / relative).is_file(), (base, relative))

    def test_search_client_matches_all_terms_and_limits_results(self):
        script = r'''
const {
  closeMenuOnEscape,
  searchEntries,
  searchEntriesWhenCurrent,
  setMenuState,
} = require("./site/site.js");
const entries = [
  {title: "ConstraintViolation", url: "/diagnostics/#constraint-violation", text: "constraint violation interval"},
  {title: "Where predicates", url: "/language/#where-predicates", text: "where predicate record"},
  {title: "Other", url: "/other/", text: "record only"},
];
const found = searchEntries(entries, "  WHERE   record ", 8);
if (JSON.stringify(found.map(row => row.url)) !== JSON.stringify(["/language/#where-predicates"])) process.exit(1);
if (searchEntries(entries, "constraint", 8)[0].title !== "ConstraintViolation") process.exit(2);
if (searchEntries(entries, "", 8).length !== 0) process.exit(3);
if (searchEntries(Array(20).fill(entries[2]), "record", 5).length !== 5) process.exit(4);
(async () => {
  let resolveIndex;
  let current = "constraint";
  const pending = searchEntriesWhenCurrent(
    new Promise((resolve) => { resolveIndex = resolve; }),
    current,
    () => current,
  );
  current = "";
  resolveIndex(entries);
  if (await pending !== null) process.exit(5);

  const attrs = new Map([["aria-expanded", "false"]]);
  let focused = false;
  const button = {
    setAttribute: (name, value) => attrs.set(name, value),
    focus: () => { focused = true; },
  };
  const header = {
    setAttribute: (name, value) => attrs.set(name, value),
    removeAttribute: (name) => attrs.delete(name),
  };
  const links = ["Install", "Learn", "Language", "Tools", "Reference", "GitHub"];
  setMenuState(button, header, true);
  if (attrs.get("aria-expanded") !== "true" || !attrs.has("data-menu-open")) process.exit(6);
  const handled = closeMenuOnEscape({ key: "Escape" }, button, header);
  if (!handled || attrs.get("aria-expanded") !== "false" || attrs.has("data-menu-open")) process.exit(7);
  if (!focused || links.join("|") !== "Install|Learn|Language|Tools|Reference|GitHub") process.exit(8);
})().catch(() => process.exit(6));
'''
        subprocess.run(["node", "-e", script], cwd=build.ROOT, check=True,
                       capture_output=True, text=True)

    def test_global_navigation_is_one_semantic_tree(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            expected = {
                "en": ("Install", "Learn", "Language", "Tools", "Reference", "GitHub"),
                "ja": ("インストール", "学ぶ", "言語", "ツール", "リファレンス", "GitHub"),
            }
            for lang in build.LANGUAGES:
                primary = "Primary" if lang == "en" else "主要ナビゲーション"
                for page in build.PAGES:
                    html = (output / lang / page.route / "index.html").read_text("utf-8")
                    self.assertEqual(html.count('class="global-nav"'), 1, (lang, page.route))
                    match = re.search(
                        rf'<nav class="global-nav" aria-label="{primary}">(.*?)</nav>',
                        html, re.S,
                    )
                    self.assertIsNotNone(match, (lang, page.route))
                    navigation = match.group(1)
                    self.assertIn('<ul id="global-links" class="global-links">', navigation)
                    for text in expected[lang]:
                        self.assertIn(f'>{text}</a>', navigation, (lang, page.route, text))
                    current_count = navigation.count('aria-current="page"')
                    self.assertEqual(current_count, 0 if page.section == "home" else 1,
                                     (lang, page.route, page.section))
                    self.assertIn('class="menu-button"', html)
                    self.assertIn('aria-controls="global-links"', html)
                    self.assertIn('aria-expanded="false"', html)
                    self.assertIn('class="search-label"', html)
                    self.assertEqual(html.count("<main"), 1)
                    self.assertIn('class="locale" aria-label="Language"', html)

    def test_version_selector_appears_only_with_multiple_documented_releases(self):
        self.assertEqual(build.version_selector("/Kakoi/", "en", "language", ("v0.3.0",)), "")
        selector = build.version_selector(
            "/Kakoi/", "ja", "diagnostics", ("v0.3.0", "v0.4.0"),
        )
        self.assertIn('aria-label="コンパイラ版"', selector)
        self.assertIn('href="/Kakoi/v0.3.0/ja/diagnostics/"', selector)
        self.assertIn('href="/Kakoi/v0.4.0/ja/diagnostics/"', selector)

    def test_documented_releases_own_their_sources(self):
        for version, release in build.DOCUMENTED_RELEASES.items():
            self.assertEqual(release["content"], build.RELEASES / version)
            self.assertTrue(release["content"].is_dir())

    def test_qualified_release_omits_preview_status(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build_pages(output, "/Kakoi/v0.3.0/", "/Kakoi/", build.CONTENT,
                              "v0.3.0", "v0.3.0", False)
            for page in (output / "index.html", output / "en/index.html"):
                self.assertNotIn("Development preview", page.read_text("utf-8"))

    def test_bilingual_tutorials_run_with_matching_compiler(self):
        verifier = build.ROOT / "scripts" / "site_walkthrough.py"
        self.assertTrue(verifier.is_file(), "missing executable documentation verifier")
        from scripts import site_walkthrough
        expected_chapters = (
            "getting-started", "numbers", "bool-char-string",
            "arrays-records-enums", "constraints", "boundary-behavior",
            "control-flow", "sets-and-sampling", "diagnostics", "reservation",
        )
        self.assertEqual(site_walkthrough.VERIFIED_BOOK_CHAPTERS, expected_chapters)
        for chapter in expected_chapters:
            pages = [
                (build.CONTENT / lang / "learn" / f"{chapter}.md").read_text("utf-8")
                for lang in build.LANGUAGES
            ]
            paired_blocks = []
            for language in ("kakoi", "sh"):
                blocks = [commands(page, language) for page in pages]
                self.assertEqual(blocks[0], blocks[1], (chapter, language))
                paired_blocks.extend(blocks[0])
            self.assertTrue(paired_blocks or chapter == "reservation", chapter)
        compiler = build.ROOT / "target" / "debug" / "kakoi"
        self.assertTrue(compiler.is_file(), "build kakoi-cli before documentation tests")
        site_walkthrough.verify(build.ROOT, compiler)

    def test_every_generated_page_has_a_valid_document_outline(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for page in output.rglob("*.html"):
                parser = DocumentOutline()
                parser.feed(page.read_text("utf-8"))
                relative = page.relative_to(output)
                expected_lang = next(
                    (part for part in relative.parts if part in build.LANGUAGES), "en",
                )
                self.assertEqual(parser.lang, expected_lang, relative)
                self.assertTrue("".join(parser.title).strip(), relative)
                self.assertEqual(parser.main_count, 1, relative)
                self.assertEqual(parser.heading_levels.count(1), 1, relative)
                self.assertTrue(parser.heading_levels, relative)
                self.assertEqual(parser.heading_levels[0], 1, relative)
                for previous, current in zip(
                        parser.heading_levels, parser.heading_levels[1:]):
                    self.assertLessEqual(current, previous + 1,
                                         (relative, parser.heading_levels))
                self.assertTrue(all(alt is not None for alt in parser.image_alts), relative)
                self.assertTrue(all(parser.nav_labels), (relative, parser.nav_labels))
                self.assertEqual(len(parser.nav_labels), len(set(parser.nav_labels)),
                                 (relative, parser.nav_labels))
                self.assertEqual(parser.skip_links, 1, relative)
                self.assertGreaterEqual(parser.current_count, 1, relative)
                self.assertFalse(parser.positive_tabindex, relative)

    def test_final_book_search_and_version_matrix(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            chapters = tuple(page.route for page in build.book_pages()[1:])
            self.assertEqual(len(chapters), 15)
            for prefix in (Path(), Path("v0.3.0")):
                url_prefix = "/Kakoi/v0.3.0/" if prefix.parts else "/Kakoi/"
                for lang in build.LANGUAGES:
                    index = json.loads(
                        (output / prefix / f"search-index.{lang}.json").read_text("utf-8")
                    )
                    for query in (
                        "rational", "where", "MissingEvidence", "wrap", "Reservation",
                    ):
                        matches = [entry for entry in index
                                   if query.casefold() in entry["text"].casefold()]
                        self.assertTrue(matches, (prefix, lang, query))
                    self.assertTrue(all(entry["url"].startswith(url_prefix) for entry in index),
                                    (prefix, lang))
                    for route in chapters:
                        self.assertTrue(
                            (output / prefix / lang / route / "index.html").is_file(),
                            (prefix, lang, route),
                        )

    def test_invalid_site_links_fail_the_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            page = output / "en" / "learn" / "index.html"
            page.write_text(page.read_text("utf-8").replace(
                'href="/Kakoi/en/learn/getting-started/"',
                'href="/Kakoi/en/missing/"', 1), "utf-8")
            with self.assertRaisesRegex(ValueError, "broken site link"):
                build.check(output, "/Kakoi/")

    def test_bilingual_setup_and_exercised_commands(self):
        pages = [(build.CONTENT / lang / "setup.md").read_text("utf-8")
                 for lang in build.LANGUAGES]
        for target in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
                       "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
                       "x86_64-apple-darwin", "aarch64-apple-darwin",
                       "x86_64-pc-windows-msvc"):
            for page in pages:
                self.assertIn(f"`{target}`", page)
        for language in ("sh", "powershell"):
            self.assertEqual(commands(pages[0], language), commands(pages[1], language))
        self.assertEqual(commands(pages[0], "sh"), [
            'curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh\n'
            'export PATH="$HOME/.local/bin:$PATH"\nkakoi --version\nkakoi doctor',
            'curl -fsSL https://saku0512.github.io/Kakoi/install.sh -o install.sh\n'
            'sh install.sh install v0.2.0',
            'sh install.sh rollback v0.2.0\nsh install.sh uninstall v0.2.0',
        ])
        self.assertEqual(len(commands(pages[0], "powershell")), 1)
        for page in pages:
            self.assertIn("LLVM 19", page)
            self.assertIn(".msi.sha256", page)
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            for lang in build.LANGUAGES:
                html = (output / lang / "setup/index.html").read_text("utf-8")
                self.assertIn('href="/Kakoi/install.sh"', html)
                self.assertIn("x86_64-pc-windows-msvc", html)


if __name__ == "__main__":
    unittest.main()
