"""Verify the two offline guides with the installed or relocated driver."""
import json
import re
import subprocess

GUIDES = ("docs/guide.md", "docs/guide.ja.md")
MATRIX = "docs/compatibility.md"
BAD = "examples/rejected/identifier.koi"
SAMPLES = ("examples/clock.koi", "examples/battle.koi", "examples/die.koi",
           "examples/identifier.koi", BAD, "examples/guard.koi",
           "examples/sum.koi", "examples/functions.koi",
           "examples/prorated-charge.koi", "examples/booking-batch.koi")
FILES = (*GUIDES, MATRIX, *SAMPLES)

# Only these invocations run. Never pass Markdown to a shell.
COMMANDS = (
    "run examples/clock.koi --interpret",
    "fmt --check examples/clock.koi",
    "run examples/die.koi --seed 2026 --interpret",
    "run examples/die.koi --seed 2026 -O3",
    "run examples/identifier.koi --interpret",
    f"check {BAD}",
    f"check {BAD} --lang ja",
    "explain ConstraintViolation",
    "run examples/guard.koi --seed 2026 --interpret",
    "run examples/guard.koi --seed 0 -O2",
    "repl <<'KOI'",
    "run examples/sum.koi --interpret",
    "run examples/functions.koi -O3",
    "check --declarations examples/functions.koi",
    "repl <<'KOI'",
    "run examples/prorated-charge.koi --interpret",
    "run examples/booking-batch.koi -O3",
)


def links(root, name, required):
    page = root / name
    text = page.read_text("utf-8")
    targets = set(re.findall(r"\]\(([^)]*)\)", text))
    missing = set(required) - targets
    if missing:
        raise ValueError(f"{name}: missing links {sorted(missing)}")
    for target in targets:
        dest = (page.parent / target).resolve()
        if not dest.is_relative_to(root.resolve()) or not dest.is_file():
            raise ValueError(f"{name}: broken local link {target}")
    return text


def transcripts(root):
    links(root, MATRIX, [name.removeprefix("docs/") for name in GUIDES])
    previous = None
    for name, other in zip(GUIDES, reversed(GUIDES)):
        text = links(root, name, [other.removeprefix("docs/"), "compatibility.md",
                                 *("../" + path for path in SAMPLES)])
        blocks = re.findall(r"^```console\n(.*?)^```$", text, re.M | re.S)
        if len(blocks) != len(COMMANDS):
            raise ValueError(f"{name}: incomplete walkthrough")
        if previous is not None and previous != blocks:
            raise ValueError(f"{name}: translations disagree on commands or results")
        previous = blocks
    for cmd, block in zip(COMMANDS, previous):
        prompt, _, output = block.partition("\n")
        if prompt != "$ kakoi " + cmd:
            raise ValueError(f"expected kakoi {cmd}, found {prompt!r}")
        data = ""
        if cmd.startswith("repl "):
            data, end, output = output.partition("\nKOI\n")
            if not end:
                raise ValueError("missing REPL terminator")
            data += "\n"
            cmd = "repl"
        yield cmd.split(), data.encode(), output.encode()


def verify(root, env):
    def run(args, data=b""):
        return subprocess.run(["kakoi", *args], input=data, cwd=root, env=env,
                              capture_output=True, timeout=60)

    # Both editions must contain identical transcripts, so execute each once.
    for args, data, expected in transcripts(root):
        result = run(args, data)
        want = (1, b"", expected) if args[:2] == ["check", BAD] else (0, expected, b"")
        if (result.returncode, result.stdout, result.stderr) != want:
            raise ValueError(f"walkthrough mismatch: {result!r}, expected {want!r}")

    records = []
    for lang in ([], ["--lang", "ja"]):
        result = run(["check", BAD, *lang, "--diagnostic-format=json"])
        if result.returncode != 1 or result.stdout or not result.stderr.endswith(b"\n"):
            raise ValueError(f"incorrect diagnostic stream: {result!r}")
        records.append(result.stderr)
    error = json.loads(records[0])
    if (records[0] != records[1] or error["version"] != 1 or error["file"] != BAD
            or error["code"] != "ConstraintViolation" or error["evidence"]["actual"] != "11"
            or error["span"] != {"start": 97, "end": 101}):
        raise ValueError(f"inconsistent identifier diagnostics: {records!r}")
