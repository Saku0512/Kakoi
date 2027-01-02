"""Replay the same effect traces through the installed interpreter and LLVM."""
from fractions import Fraction
from itertools import product
import json
from math import factorial
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import unittest
from unittest.mock import patch


LEVELS = ("--interpret", "-O0", "-O1", "-O2", "-O3")
ROOT = Path(__file__).resolve().parents[1]
V040_ACCEPTED = {
    "prorated-charge.koi": (
        b"rate 2999 cents per 60 minutes\n"
        b"below 92969/60 1549\n"
        b"half 2999/2 1500\n"
        b"above 86971/60 1450\n"
        b"bounds 0 65535\n"
    ),
    "booking-batch.koi": (
        b"rooms [101, 205, 410]\n"
        b"original [{600, Saku, 101, 540, 7}, {660, Mina, 205, 600, 8}, "
        b"{780, Alex, 410, 720, 9}]\n"
        b"updated [{600, Saku, 101, 540, 7}, {690, Mina, 205, 600, 8}, "
        b"{780, Alex, 410, 720, 9}]\n"
    ),
}
V040_REJECTED = {
    # A leaf value is individually valid, but violates the enclosing record
    # predicate.  Every engine must reject before emitting or committing it.
    "booking-batch-invariant.koi": "ConstraintViolation",
}
POLICIES = r"""type Limit is int[-2..2]=>clamp;
type Dial is int[-2..2]=>wrap;
type Mirror is int[-2..2]=>bounce;
type Step is int[-5|-1|1|5];
fn main(){
    let mut c:Limit=2; let mut w:Dial=2; let mut b:Mirror=2;
    let mut tag:string="海";
    for(i in int[-1|1..2]){
        let d:Step=?Step;
        print(tag,d);
        if(d<0 || ?bool){
            if(d<0){tag="e\u{301}";}else{tag="🌙";}
            c+=base(d); w+=base(d); b+=base(d);
        }else{tag="\u{0}a";}
        print(i,d,d,tag,tag in string[len:2,bytes:3],c,w,b);
    }
    print(tag,c,w,b,?int[0..255]);
}
"""

EFFECTS = """fn main(){
    for(i in int[9..8]){print(?bool);}
    for(i in int[1..2]){
        let gate:bool=?bool;
        print("試",i,gate);
        if(gate && ?bool){
            let n:int=?int[0..255];
            print(n,n,12/?int[0..1],?bool);
        }else{print(?int[0..255]);}
    }
    print(?int[0..255]);
}
"""


def policy_cases():
    # Enumerate every reachable input path. A negative step skips the Boolean.
    choices = [(-5, None), (-1, None), (1, 0), (1, 1), (5, 0), (5, 1)]
    for path in product(choices, repeat=3):
        c = w = b = 2
        tag = "海"
        ranks, lines = [], []
        for i, (d, gate) in zip((-1, 1, 2), path):
            ranks.append((-5, -1, 1, 5).index(d))
            if gate is not None:
                ranks.append(gate)
            lines.append(f"{tag} {d}\n")
            if gate == 0:
                tag = "\0a"
            else:
                tag = "e\u0301" if d < 0 else "🌙"
                # Walk one unit at a time, reversing only the bounce direction.
                step = direction = 1 if d > 0 else -1
                for _ in range(abs(d)):
                    c = max(-2, min(2, c + step))
                    w = -w if w == 2 * step else w + step
                    if b == 2 * direction:
                        direction *= -1
                    b += direction
            match = str(len(tag) == 2 and len(tag.encode()) == 3).lower()
            lines.append(f"{i} {d} {d} {tag} {match} {c} {w} {b}\n")
        # This rank fits the final draw only, exposing stray earlier draws.
        ranks.append(211)
        lines.append(f"{tag} {c} {w} {b} 211\n")
        yield ",".join(map(str, ranks)), (0, "".join(lines).encode(), b"")


def failure(output, reason):
    return 1, output, f"Kakoi runtime error: {reason}\n".encode()


def effect_cases():
    prefix = "試 1 false\n42\n試 2 true\n".encode()
    line = b"184 184 12 false\n"
    yield "0,42,1,1,184,1,0,202,bad", (0, prefix + line + b"202\n", b"")
    yield "0,42,1,1,184,1,0", failure(prefix + line, "ChoiceExhausted")
    yield "0,42,1,1,184,1", failure(prefix, "ChoiceExhausted")
    yield "0,42,1,1,184,1,2", failure(prefix, "InvalidRank")
    yield "0,42,1,1,184,0,bad", failure(prefix, "ZeroDivisor")


def llvm(tool):
    directory = os.getenv("KAKOI_LLVM_BIN")
    return str(Path(directory) / tool) if directory else tool + "-19"


def versions():
    for tool in ("kakoi", "kakoic", llvm("opt"), llvm("llc"), os.getenv("CC", "cc")):
        try:
            result = subprocess.run([tool, "--version"], capture_output=True, timeout=5)
            info = (result.stdout or result.stderr).decode(errors="replace").partition("\n")[0]
        except (OSError, subprocess.TimeoutExpired) as exc:
            info = str(exc)
        yield f"{tool}: {info}"


def verify_kir(src, populations):
    # Compare byte offsets and domains, independent of register numbering.
    sites = [m.start() for m in re.finditer(rb"\?", src.read_bytes())]
    if len(sites) != len(populations):
        raise ValueError("expected a population or an explicit skip for every source draw")
    expected = {at: domain for at, domain in zip(sites, populations) if domain is not None}
    kir = src.with_suffix(".kir").read_bytes()
    # A dictionary alone would silently hide a duplicate declaration.
    lines = kir.splitlines()
    declarations = [line for line in lines if line.startswith(b"@population")]
    domains = dict(re.findall(rb"^(@population\d+) = (.+)$", kir, re.M))
    if len(domains) != len(declarations) or sorted(domains.values()) != sorted(set(expected.values())):
        raise ValueError(f"unexpected KIR populations: {declarations!r}")
    # Both fixtures finish with one print and a single exit.
    if (not lines or not re.fullmatch(rb"exit +; bytes \d+\.\.\d+", lines[-1])
            or any(line.startswith(b"exit") for line in lines[:-1])):
        raise ValueError(f"expected one final KIR exit, got {kir!r}")
    draws = {}
    for line in lines:
        if b" = draw " not in line:
            continue
        match = re.fullmatch(rb"%\d+: (Int|Bool) = draw (@population\d+) +; bytes (\d+)\.\.(\d+)", line)
        if not match:
            raise ValueError(f"malformed draw: {line!r}")
        kind, ref, start, end = match.groups()
        offset = int(start)
        if (offset in draws or int(end) != offset + 1 or ref not in domains
                or not domains[ref].startswith(kind.lower())):
            raise ValueError(f"invalid draw: {line!r}")
        draws[offset] = domains[ref]
    if draws != expected:
        raise ValueError(f"expected KIR draws {expected!r}, got {kir!r}")


def verify_module(path):
    # LLVM's verifier also accepts empty and declaration-only modules.
    data = path.read_bytes()
    if (b'target triple = "x86_64-unknown-linux-gnu"' not in data.splitlines()
            or not re.search(rb"^define .*i32 @main\(\).*\{$", data, re.M)
            or not re.search(rb"^ +%\S+ = .*call i64 @koi_v1_draw\(", data, re.M)):
        raise ValueError(f"missing target, main definition or draw call in {path.name}")


def checked(src, level, args, expected=(0, b"", b""), *, ranks=None, before=(), verify=None):
    env = os.environ.copy()
    env.pop("KAKOI_TEST_RANKS", None)
    command = shlex.join(args)
    if ranks is not None:
        env["KAKOI_TEST_RANKS"] = ranks
        command = f"KAKOI_TEST_RANKS={shlex.quote(ranks)} {command}"
    try:
        p = subprocess.run(args, cwd=src.parent, capture_output=True, timeout=45, env=env)
        actual = p.returncode, p.stdout, p.stderr
        if actual == expected:
            if verify is not None:
                verify()
            return
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        actual = exc
    # Include source and commands in the log even after the scratch directory goes away.
    replay = [f"cat > {src.name} <<'KOI'", src.read_text(encoding="utf-8").rstrip(), "KOI",
              "unset KAKOI_TEST_RANKS", *(shlex.join(cmd) for cmd in before), command]
    raise AssertionError("\n".join([
        f"{level} expected (exit, stdout, stderr) {expected!r}, got {actual!r}",
        *versions(), "Reproduce with", *replay,
    ]))


class Differential(unittest.TestCase):
    def exercise(self, source, cases, *, count, kir_draws, seeded=False):
        rows = list(cases())
        self.assertEqual(len(rows), count)
        self.assertEqual(len({ranks for ranks, _ in rows}), count)
        with tempfile.TemporaryDirectory() as directory:
            src = Path(directory) / "case.koi"
            src.write_text(source, encoding="utf-8")
            # Emitting KIR invokes the compiler's verifier before optimization.
            checked(src, "KIR", ["kakoic", src.name, "--emit", "kir", "-o", "case.kir"],
                    verify=lambda: verify_kir(src, kir_draws))
            for level in LEVELS:
                with self.subTest(level=level):
                    run = ["kakoi", "run", src.name, level]
                    args, before = run, []
                    if level != "--interpret":
                        executable = "case" + level
                        module = executable + ".ll"
                        emit = ["kakoic", src.name, level, "--emit", "llvm-ir", "-o", module]
                        checked(src, level, emit, verify=lambda: verify_module(src.parent / module))
                        checked(src, level, [llvm("opt"), "-passes=verify", "-disable-output",
                                             module], before=[emit])
                        build = ["kakoi", "build", src.name, level, "-o", executable]
                        checked(src, level, build)
                        args, before = ["./" + executable], [build]
                    for ranks, expected in rows:
                        checked(src, level, args, expected, ranks=ranks, before=before)
                    if seeded:
                        # SplitMix64 seed 35 begins 5b b0 aa df 25 b8 5c.
                        # Ranks (1,0,170) then (1,1,184,0) fail on the second iteration.
                        expected = failure("試 1 true\n170\n試 2 true\n".encode(), "ZeroDivisor")
                        checked(src, level, [*run, "--seed", "35"], expected, ranks="bad")

    def test_checked_integer_widths(self):
        bounds = [(f"{prefix}{bits}", lo, hi)
                  for bits in (8, 16, 32, 64)
                  for prefix, lo, hi in (("i", -(1 << (bits - 1)), (1 << (bits - 1)) - 1),
                                         ("u", 0, (1 << bits) - 1))]
        body = "".join(f"print({ty}({lo}),{ty}({hi}));" for ty, lo, hi in bounds)
        expected = "".join(f"{lo} {hi}\n" for _, lo, hi in bounds).encode()
        # A zero divisor occurs after the completed prints; no result from
        # the failing expression can be printed or stored.
        src = "fn main(){" + body + "print(i64(-9223372036854775808)/?i8[-1..0]);}"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "widths.koi"
            path.write_text(src, encoding="utf-8")
            for level in LEVELS:
                with self.subTest(level=level):
                    run = ["kakoi", "run", path.name, level]
                    checked(path, level, run, (0, expected + b"9223372036854775808\n", b""), ranks="0")
                    checked(path, level, run, failure(expected, "ZeroDivisor"), ranks="1")

    def test_v040_release_scenarios_and_failed_composite_write(self):
        examples = ROOT / "examples"
        for name, expected in V040_ACCEPTED.items():
            source = examples / name
            for level in LEVELS:
                with self.subTest(name=name, level=level):
                    checked(source, level, ["kakoi", "run", source.name, level],
                            (0, expected, b""))

        for name, code in V040_REJECTED.items():
            source = examples / "rejected" / name
            diagnostics = []
            for level in LEVELS:
                with self.subTest(name=name, level=level):
                    result = subprocess.run(
                        ["kakoi", "run", source.name, level, "--diagnostic-format=json"],
                        cwd=source.parent, capture_output=True, timeout=45,
                    )
                    self.assertEqual((result.returncode, result.stdout), (1, b""))
                    record = json.loads(result.stderr)
                    self.assertEqual(record["code"], code)
                    self.assertEqual(record["file"], source.name)
                    diagnostics.append(result.stderr)
            self.assertEqual(len(set(diagnostics)), 1)

    def test_pure_helper_in_custom_correction_at_every_level(self):
        programs = (
            ("type T is int[0..1] { overflow => respawn(0) + 0; };"
             "fn respawn(i: int) -> int { return i; }"
             "fn main() { print(T(2)); }", (None,)),
            ("type T is int[0..1] { overflow => fix(value); };"
             "fn fix(i: int) -> int { return i-i; }"
             "fn main() { let n: int = ?int[2..3]; print(T(n)); }", ("0", "1")),
        )
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "helper.koi"
            for program, ranks in programs:
                source.write_text(program, encoding="utf-8")
                for level in LEVELS:
                    for rank in ranks:
                        with self.subTest(program=program, level=level, rank=rank):
                            checked(source, level, ["kakoi", "run", source.name, level],
                                    (0, b"0\n", b""), ranks=rank)

    def test_nested_joins_and_policy_writes(self):
        self.exercise(POLICIES, policy_cases, count=216,
                      kir_draws=(b"int[-5..-5 | -1..-1 | 1..1 | 5..5]", b"bool", b"int[0..255]"))

    def test_effect_order_and_failure(self):
        # The leading empty loop emits no draw.
        self.exercise(EFFECTS, effect_cases, count=5, seeded=True,
                      kir_draws=(None, b"bool", b"bool", b"int[0..255]", b"int[0..1]",
                                 b"bool", b"int[0..255]", b"int[0..255]"))

    def test_optimized_exact_aggregate_float_and_replay(self):
        source = """fn factorial(n:int)->int{
            if(n<=1){return 1;}return n*factorial(n-1);
        }
        fn main(){
            let x:int=?int[9223372036854775807..9223372036854775808];
            let original:array<int>=[x,2];
            let mut updated:array<int>=original;
            for(i in int[1..3]){updated[0]+=1;}
            print(original[0],updated[0],factorial(5),
                  rational(1)/rational(2)+rational(1)/rational(3),
                  -0.0,1.0/0.0,0.0/0.0);
            print(1/?int[0..1]);
        }"""
        def first_line(rank):
            x = 2**63 - 1 + rank
            return (f"{x} {x+3} {factorial(5)} {Fraction(1, 2)+Fraction(1, 3)} "
                    "-0.0 Infinity NaN\n").encode()

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "qualification.koi"
            path.write_text(source, encoding="utf-8")
            reference = None
            reference_path = path.parent / "reference.trace"
            for level in LEVELS:
                with self.subTest(level=level):
                    command = ["kakoi", "run", path.name, level]
                    if level != "--interpret":
                        executable = path.parent / ("output" + level)
                        checked(path, level, ["kakoi", "build", path.name, level, "-o", str(executable)])
                        command = [str(executable)]
                    trace = path.parent / ("choices" + level + ".trace")
                    with patch.dict(os.environ, {"KAKOI_TRACE_OUT": str(trace)}):
                        checked(path, level, command, (0, first_line(0) + b"1\n", b""),
                                ranks="0,1")
                    recorded = trace.read_bytes()
                    self.assertEqual(len(recorded.splitlines()), 4)
                    if reference is None:
                        reference = recorded
                        reference_path.write_bytes(recorded)
                    else:
                        self.assertEqual(recorded, reference)
                    with patch.dict(os.environ, {"KAKOI_TRACE_IN": str(reference_path)}):
                        checked(path, level, command, (0, first_line(0) + b"1\n", b""))
                    checked(path, level, command,
                            failure(first_line(1), "ZeroDivisor"), ranks="1,0")


class FailureReporting(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.src = Path(directory.name) / "case.koi"
        self.src.write_text(EFFECTS, encoding="utf-8")

    def test_emitted_artifacts_must_contain_the_program(self):
        module = self.src.with_suffix(".ll")
        for data in (b"", b'target triple = "x86_64-unknown-linux-gnu"\ndeclare i32 @main()\n'):
            module.write_bytes(data)
            with self.assertRaises(ValueError):
                verify_module(module)

        self.src.write_bytes(b"fn main(){print(?bool);}")
        kir = self.src.with_suffix(".kir")
        valid = b"@population1 = bool\n%1: Bool = draw @population1  ; bytes 16..17\nexit  ; bytes 0..1\n"
        kir.write_bytes(valid)
        verify_kir(self.src, (b"bool",))
        for data in (b"@population1 = int[0..1]\n" + valid,
                     b"@population2 = bool\n" + valid, valid + b"exit  ; bytes 0..1\n",
                     valid.replace(b"16..17", b"17..18"), valid.replace(b"exit ", b"exit bogus "),
                     valid.replace(b"draw @population1", b"draw @population2"),
                     valid.replace(b"bool", b"int[0..1]")):
            kir.write_bytes(data)
            with self.assertRaises(ValueError):
                verify_kir(self.src, (b"bool",))

    def test_mismatch_reproducer(self):
        for actual in [(1, b"", b""), (0, b"\0", b""), (0, b"", b"unexpected")]:
            with self.subTest(actual=actual), patch("subprocess.run") as run:
                version = subprocess.CompletedProcess([], 0, b"test version\n", b"")
                run.side_effect = [subprocess.CompletedProcess([], *actual)] + [version] * 5
                with self.assertRaises(AssertionError) as caught:
                    checked(self.src, "-O2", ["./case"], ranks="0,42",
                            before=[["kakoi", "build", "case.koi", "-O2", "-o", "case"]])
                for token in [repr(actual), EFFECTS, "kakoic: test version",
                              llvm("opt") + ": test version", llvm("llc") + ": test version",
                              "kakoi build case.koi -O2 -o case", "KAKOI_TEST_RANKS=0,42 ./case"]:
                    self.assertIn(token, str(caught.exception))

    def test_seeded_timeout_keeps_replay(self):
        args = ["kakoi", "run", "case.koi", "-O3", "--seed", "35"]
        with patch("subprocess.run", side_effect=subprocess.TimeoutExpired(args, 45)):
            with self.assertRaises(AssertionError) as caught:
                checked(self.src, "-O3", args, ranks="bad")
        self.assertIn("TimeoutExpired", str(caught.exception))
        self.assertIn("KAKOI_TEST_RANKS=bad kakoi run case.koi -O3 --seed 35", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
