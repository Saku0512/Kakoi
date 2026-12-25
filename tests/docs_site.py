"""Integration checks for the bilingual, nested GitHub Pages output."""

from pathlib import Path
import re
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "site"))
import build


def commands(source, language):
    return re.findall(r"```" + language + r"\n(.*?)\n```", source, re.S)


class DocumentationSite(unittest.TestCase):
    def test_languages_and_nested_routes(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            self.assertEqual((output / "install.sh").read_bytes(),
                             (build.ROOT / "site" / "install.sh").read_bytes())
            self.assertIn('Development preview / 開発プレビュー',
                          (output / "index.html").read_text("utf-8"))
            for lang, other in (("en", "ja"), ("ja", "en")):
                for page in build.PAGES:
                    html = (output / lang / page / "index.html").read_text("utf-8")
                    self.assertIn(f'<html lang="{lang}">', html)
                    self.assertIn(f'hreflang="{other}" href="/Kakoi/{other}/{page + "/" if page else ""}"', html)
                    self.assertIn('href="#content"', html)
                    self.assertIn('aria-current="page"', html)
                    self.assertIn('href="/Kakoi/style.css"', html)
                    self.assertIn('/edit/release/v0.3.0/site/content/', html)
                    self.assertIn(f'<p class="preview" role="status">{build.TEXT[lang]["preview"]}</p>', html)

    def test_invalid_site_links_fail_the_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            build.build(output, "/Kakoi/")
            page = output / "en" / "learn" / "index.html"
            page.write_text(page.read_text("utf-8").replace(
                'href="/Kakoi/en/learn/clock/"', 'href="/Kakoi/en/missing/"', 1), "utf-8")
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
