"""Execute the bilingual site tutorial with the compiler from this checkout."""

from __future__ import annotations

import json
from html.parser import HTMLParser
from pathlib import Path
import re
import subprocess
import tempfile

GUIDES = (
    "site/en/learn/reservation/index.html",
    "site/ja/learn/reservation/index.html",
)
LANGUAGE_GUIDES = (
    "site/en/language/index.html",
    "site/ja/language/index.html",
)
VERIFIED_BOOK_CHAPTERS = (
    "getting-started",
    "numbers",
    "bool-char-string",
    "arrays-records-enums",
    "constraints",
    "boundary-behavior",
    "control-flow",
    "sets-and-sampling",
    "diagnostics",
    "reservation",
)
ACCEPTED_BOOK_EXAMPLES = {
    "getting-started": (b"Saku 0\n", []),
    "numbers": (b"256\n", []),
    "bool-char-string": (b"true K Kakoi\n", []),
    "arrays-records-enums": (b"[1, 2]\n", []),
    "constraints": (b"4\n", []),
    "boundary-behavior": (b"0 7\n", []),
    "control-flow": (b"15\n", []),
    "sets-and-sampling": (b"1 6 6 4\n", ["--seed", "2026"]),
}
REJECTED_BOOK_EXAMPLES = {
    "diagnostics": (1, "ConstraintViolation"),
}


class CodeBlockParser(HTMLParser):
    def __init__(self, language: str):
        super().__init__()
        self.language = language
        self.in_block = False
        self.current: list[str] = []
        self.blocks: list[str] = []

    def handle_starttag(self, tag, attrs):
        if tag != "pre":
            return
        classes = dict(attrs).get("class", "").split()
        if self.language in classes:
            self.in_block = True
            self.current = []

    def handle_endtag(self, tag):
        if tag == "pre" and self.in_block:
            self.blocks.append("".join(self.current).strip("\n"))
            self.in_block = False

    def handle_data(self, data):
        if self.in_block:
            self.current.append(data)


def html_code_blocks(source: str, language: str) -> list[str]:
    parser = CodeBlockParser(language)
    parser.feed(source)
    return parser.blocks


def console_blocks(source: str) -> list[str]:
    return html_code_blocks(source, "console")


def local_targets(source: str, language: str) -> set[str]:
    targets = set(re.findall(r'href="(/Kakoi/[^"]*)"', source))
    return {target.replace("/en/", "/LANGUAGE/").replace("/ja/", "/LANGUAGE/")
            for target in targets}


def run(compiler: Path, root: Path, args: list[str], status: int = 0):
    result = subprocess.run(
        [str(compiler), *args], cwd=root, capture_output=True, timeout=60,
    )
    if result.returncode != status:
        raise ValueError(
            f"documentation command returned {result.returncode}, expected {status}: "
            f"{args!r}\n{result.stderr.decode(errors='replace')}"
        )
    return result


def verify_book_examples(root: Path, compiler: Path) -> None:
    with tempfile.TemporaryDirectory() as directory:
        examples = Path(directory)
        for chapter in VERIFIED_BOOK_CHAPTERS:
            sources = [
                (root / "site" / language / "learn" / chapter
                 / "index.html").read_text("utf-8")
                for language in ("en", "ja")
            ]
            blocks = [html_code_blocks(source, "kakoi") for source in sources]
            if blocks[0] != blocks[1]:
                raise ValueError(f"{chapter}: bilingual Kakoi examples disagree")
            if chapter == "reservation":
                continue
            if not blocks[0]:
                raise ValueError(f"{chapter}: missing verified Kakoi example")
            sample = examples / f"{chapter}.koi"
            sample.write_text(blocks[0][0], encoding="utf-8")
            if chapter in ACCEPTED_BOOK_EXAMPLES:
                expected, extra = ACCEPTED_BOOK_EXAMPLES[chapter]
                checked = run(compiler, root, ["check", str(sample)])
                if checked.stdout or checked.stderr:
                    raise ValueError(f"{chapter}: successful check must be silent")
                executed = run(
                    compiler, root,
                    ["run", str(sample), *extra, "--interpret"],
                )
                if executed.stdout != expected or executed.stderr:
                    raise ValueError(
                        f"{chapter}: output changed: {executed!r}, expected {expected!r}"
                    )
            else:
                status, code = REJECTED_BOOK_EXAMPLES[chapter]
                rejected = run(
                    compiler, root,
                    ["check", str(sample), "--diagnostic-format=json"],
                    status=status,
                )
                if rejected.stdout or not rejected.stderr.endswith(b"\n"):
                    raise ValueError(f"{chapter}: invalid diagnostic stream")
                record = json.loads(rejected.stderr)
                if record.get("code") != code:
                    raise ValueError(
                        f"{chapter}: diagnostic changed: {record!r}, expected {code}"
                    )


def verify(root: Path, compiler: Path) -> None:
    verify_book_examples(root, compiler)
    pages = [(root / name).read_text("utf-8") for name in GUIDES]
    blocks = [console_blocks(page) for page in pages]
    if not blocks[0] or blocks[0] != blocks[1]:
        raise ValueError("reservation tutorial commands or expected results disagree")
    if local_targets(pages[0], "en") != local_targets(pages[1], "ja"):
        raise ValueError("reservation tutorial language links disagree")

    checked = run(compiler, root, ["check", "examples/clock.koi"])
    if checked.stdout or checked.stderr:
        raise ValueError("a successful clock check must be silent")
    clock = run(compiler, root, ["run", "examples/clock.koi", "--interpret"])
    if clock.stdout != b"Saku 0\n" or clock.stderr:
        raise ValueError(f"clock tutorial output changed: {clock!r}")

    command, output = blocks[0][0].split("\n", 1)
    if command != "$ kakoi run examples/reservation.koi --interpret":
        raise ValueError(f"unexpected reservation command: {command}")
    accepted = run(compiler, root, command.removeprefix("$ kakoi ").split())
    if accepted.stdout != (output + "\n").encode() or accepted.stderr:
        raise ValueError(f"reservation tutorial output changed: {accepted!r}")

    command, code = blocks[0][1].strip().split("\n", 1)
    expected_args = [
        "check", "examples/rejected/reservation-reversed.koi",
        "--diagnostic-format=json",
    ]
    if command.removeprefix("$ kakoi ").split() != expected_args:
        raise ValueError(f"unexpected rejected reservation command: {command}")
    records = []
    for language in ([], ["--lang", "ja"]):
        result = run(compiler, root, [*expected_args, *language], status=1)
        if result.stdout or not result.stderr.endswith(b"\n"):
            raise ValueError(f"invalid diagnostic stream: {result!r}")
        record = json.loads(result.stderr)
        if record["version"] != 1 or record["code"] != code:
            raise ValueError(f"reservation diagnostic changed: {record!r}")
        records.append((record["code"], record["span"]))
    if records[0] != records[1]:
        raise ValueError(f"localized reservation diagnostics disagree: {records!r}")

    documented_programs = (
        (
            "$ kakoi run examples/prorated-charge.koi --interpret",
            b"rate 2999 cents per 60 minutes\nbelow 92969/60 1549\n"
            b"half 2999/2 1500\nabove 86971/60 1450\nbounds 0 65535\n",
        ),
        (
            "$ kakoi run examples/booking-batch.koi --interpret",
            b"rooms [101, 205, 410]\n"
            b"original [{600, Saku, 101, 540, 7}, {660, Mina, 205, 600, 8}, "
            b"{780, Alex, 410, 720, 9}]\n"
            b"updated [{600, Saku, 101, 540, 7}, {690, Mina, 205, 600, 8}, "
            b"{780, Alex, 410, 720, 9}]\n",
        ),
    )
    for block, (expected_command, expected_output) in zip(
        blocks[0][2:], documented_programs, strict=True,
    ):
        command, _ = block.split("\n", 1)
        if command != expected_command:
            raise ValueError(f"unexpected v0.4 command: {command}")
        result = run(compiler, root, command.removeprefix("$ kakoi ").split())
        if result.stdout != expected_output or result.stderr:
            raise ValueError(f"v0.4 tutorial output changed: {result!r}")

    language_pages = [(root / name).read_text("utf-8") for name in LANGUAGE_GUIDES]
    examples = [html_code_blocks(page, "kakoi") for page in language_pages]
    if len(examples[0]) != 1 or examples[0] != examples[1]:
        raise ValueError("language reference examples disagree")
    with tempfile.TemporaryDirectory() as directory:
        sample = Path(directory) / "language-tour.koi"
        sample.write_text(examples[0][0], encoding="utf-8")
        checked = run(compiler, root, ["check", str(sample)])
        if checked.stdout or checked.stderr:
            raise ValueError("a successful language sample check must be silent")
        executed = run(compiler, root, ["run", str(sample), "--interpret"])
        if executed.stdout != b"confirmed ABC 540 600\n" or executed.stderr:
            raise ValueError(f"language reference output changed: {executed!r}")


if __name__ == "__main__":
    repository = Path(__file__).resolve().parents[1]
    verify(repository, repository / "target" / "debug" / "kakoi")
