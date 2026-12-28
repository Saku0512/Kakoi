"""Stage the checked documentation site for preview or release publication."""

from __future__ import annotations

import argparse
from pathlib import Path
import shutil


PREVIEW_BANNERS = {
    "en": (
        '<p class="preview" role="status">Development preview · '
        'compiler v0.4.0 is not released</p>'
    ),
    "ja": (
        '<p class="preview" role="status">開発プレビュー · '
        'コンパイラ v0.4.0 は未リリースです</p>'
    ),
}


def current_pages(site: Path) -> tuple[Path, ...]:
    return (
        site / "index.html",
        *sorted((site / "en").rglob("index.html")),
        *sorted((site / "ja").rglob("index.html")),
    )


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
            page.write_text(source_text, encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--mode", choices=("preview", "release"), required=True)
    args = parser.parse_args()
    stage(args.source, args.output, args.mode)


if __name__ == "__main__":
    main()
