"""Stage the checked documentation site for preview or release publication."""

from __future__ import annotations

import argparse
from pathlib import Path
import shutil


PREVIEW_BANNERS = {
    "en": (
        '<p class="preview" role="status">Development preview · '
        'compiler v0.6.0 is not released</p>'
    ),
    "ja": (
        '<p class="preview" role="status">開発プレビュー · '
        'コンパイラ v0.6.0 は未リリースです</p>'
    ),
}
CURRENT_VERSION = "v0.6.0"
PREVIOUS_VERSIONS = ("v0.3.0", "v0.4.0", "v0.5.0")
VERSION_SWITCHERS = {
    "en": (
        '<nav class="version-switcher" aria-label="Documentation version">'
        '<a href="/Kakoi/v0.3.0/">v0.3.0</a>'
        '<a href="/Kakoi/v0.4.0/">v0.4.0</a>'
        '<a href="/Kakoi/v0.5.0/">v0.5.0</a>'
        '<span aria-current="page">v0.6.0</span></nav>'
    ),
    "ja": (
        '<nav class="version-switcher" aria-label="ドキュメントのバージョン">'
        '<a href="/Kakoi/v0.3.0/ja/">v0.3.0</a>'
        '<a href="/Kakoi/v0.4.0/ja/">v0.4.0</a>'
        '<a href="/Kakoi/v0.5.0/ja/">v0.5.0</a>'
        '<span aria-current="page">v0.6.0</span></nav>'
    ),
}
VERSIONED_FILES = (
    "index.html",
    "favicon.svg",
    "install.sh",
    "search-index.en.json",
    "search-index.ja.json",
    "style.css",
)


def current_pages(site: Path) -> tuple[Path, ...]:
    return (
        site / "index.html",
        *sorted((site / "en").rglob("index.html")),
        *sorted((site / "ja").rglob("index.html")),
    )


def archive_current_release(site: Path) -> None:
    archive = site / CURRENT_VERSION
    if archive.exists():
        raise FileExistsError(f"versioned documentation already exists: {archive}")
    archive.mkdir()
    for name in VERSIONED_FILES:
        shutil.copy2(site / name, archive / name)
    for name in ("en", "ja", "assets"):
        shutil.copytree(site / name, archive / name)

    old = "/Kakoi/"
    new = f"/Kakoi/{CURRENT_VERSION}/"
    for path in archive.rglob("*"):
        if path.suffix not in {".html", ".js", ".json", ".css", ".sh"}:
            continue
        source = path.read_text(encoding="utf-8")
        preserved = [(f"/Kakoi/{version}/", f"__KAKOI_PRIOR_{index}__/")
                     for index, version in enumerate(PREVIOUS_VERSIONS)]
        for previous, placeholder in preserved:
            source = source.replace(previous, placeholder)
        source = source.replace(
            "https://saku0512.github.io/Kakoi/",
            f"https://saku0512.github.io{new}",
        )
        source = source.replace(f'"{old}', f'"{new}')
        for previous, placeholder in preserved:
            source = source.replace(placeholder, previous)
        path.write_text(source, encoding="utf-8")


def stage(source: Path, output: Path, mode: str) -> None:
    source = source.resolve()
    output = output.resolve()
    if output == source or source in output.parents:
        raise ValueError("publication output must be outside the checked site")
    if output.exists():
        raise FileExistsError(f"publication output already exists: {output}")
    for path in source.rglob("*"):
        if path.is_symlink():
            raise ValueError(f"site contains a symbolic link: {path}")

    shutil.copytree(source, output)
    pages = current_pages(output)
    if len(pages) != 55 or any(not page.is_file() for page in pages):
        raise ValueError("unexpected current documentation route inventory")

    for page in pages:
        language = "ja" if output / "ja" in page.parents else "en"
        source_text = page.read_text(encoding="utf-8")
        banner = PREVIEW_BANNERS[language]
        if source_text.count(banner) != 1:
            raise ValueError(f"expected one preview banner in {page}")
        if source_text.count('data-publication="preview"') != 1:
            raise ValueError(f"expected preview publication metadata in {page}")
        if mode == "release":
            source_text = source_text.replace(banner, "", 1)
            source_text = source_text.replace(
                'data-publication="preview"', 'data-publication="release"', 1,
            )
            locale = '<nav class="locale"'
            if source_text.count(locale) != 1:
                raise ValueError(f"expected one language selector in {page}")
            source_text = source_text.replace(
                locale, VERSION_SWITCHERS[language] + locale, 1,
            )
            page.write_text(source_text, encoding="utf-8")
    if mode == "release":
        archive_current_release(output)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--mode", choices=("preview", "release"), required=True)
    args = parser.parse_args()
    stage(args.source, args.output, args.mode)


if __name__ == "__main__":
    main()
