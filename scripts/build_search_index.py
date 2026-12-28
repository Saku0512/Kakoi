"""Build the bilingual client-side search indexes from checked HTML pages."""

from __future__ import annotations

from html.parser import HTMLParser
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / "site"


class Sections(HTMLParser):
    def __init__(self, route: str):
        super().__init__()
        self.route = route
        self.ignored = 0
        self.heading: tuple[int, str] | None = None
        self.in_heading = False
        self.heading_text: list[str] = []
        self.section_text: list[str] = []
        self.sections: list[dict[str, str]] = []

    def handle_starttag(self, tag, attrs):
        if tag in {"header", "nav", "aside", "footer", "script", "style", "button"}:
            self.ignored += 1
            return
        if not self.ignored and tag in {f"h{level}" for level in range(1, 7)}:
            self.finish_section()
            self.heading = (int(tag[1]), dict(attrs).get("id", ""))
            self.in_heading = True
            self.heading_text = []
            self.section_text = []

    def handle_endtag(self, tag):
        if tag in {f"h{level}" for level in range(1, 7)}:
            self.in_heading = False
        if tag in {"header", "nav", "aside", "footer", "script", "style", "button"}:
            self.ignored -= 1

    def handle_data(self, data):
        if self.ignored or self.heading is None:
            return
        self.section_text.append(data)
        if self.in_heading:
            self.heading_text.append(data)

    @staticmethod
    def normalize(parts: list[str]) -> str:
        return " ".join("".join(parts).split())

    def finish_section(self):
        if self.heading is None:
            return
        level, anchor = self.heading
        title = self.normalize(self.heading_text)
        text = self.normalize(self.section_text)
        if title and text:
            url = self.route if level == 1 else f"{self.route}#{anchor}"
            self.sections.append({"title": title, "url": url, "text": text})

    def finish(self) -> list[dict[str, str]]:
        self.finish_section()
        return self.sections


def build(language: str) -> list[dict[str, str]]:
    entries: list[dict[str, str]] = []
    base = SITE / language
    for page in sorted(base.rglob("index.html")):
        relative = page.parent.relative_to(base).as_posix()
        route = f"/Kakoi/{language}/"
        if relative != ".":
            route += f"{relative}/"
        parser = Sections(route)
        parser.feed(page.read_text(encoding="utf-8"))
        entries.extend(parser.finish())
    return entries


def main() -> None:
    for language in ("en", "ja"):
        destination = SITE / f"search-index.{language}.json"
        destination.write_text(
            json.dumps(build(language), ensure_ascii=False, separators=(",", ":")),
            encoding="utf-8",
        )


if __name__ == "__main__":
    main()
