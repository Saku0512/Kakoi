"""Replay the same effect traces through the installed interpreter and LLVM."""
from itertools import product
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import unittest
from unittest.mock import patch


LEVELS = ("--interpret", "-O0", "-O1", "-O2", "-O3")
POLICIES = r"""type Limit=int[-2..2]=>clamp;
type Dial=int[-2..2]=>wrap;
type Mirror=int[-2..2]=>bounce;
type Step=int[-5|-1|1|5];
fn main(){
    var c:Limit=2; var w:Dial=2; var b:Mirror=2;
    var tag="海";
    for(i in int[-1|1..2]){
        let d=?Step;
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
        let gate=?bool;
        print("試",i,gate);
        if(gate && ?bool){
            let n=?int[0..255];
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


def checked(src, level, args, expected=(0, b"", b""), *, ranks=None, before=(), kir_draws=None):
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
            if kir_draws is None:
                return
            kir = src.with_suffix(".kir").read_bytes()
            if kir.count(b" = draw @population") == kir_draws and b"\nexit " in kir:
                return
            actual = f"expected {kir_draws} static draws and an exit in KIR, got {kir!r}"
    except (OSError, subprocess.TimeoutExpired) as exc:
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
                    kir_draws=kir_draws)
            for level in LEVELS:
                with self.subTest(level=level):
                    run = ["kakoi", "run", src.name, level]
                    args, before = run, []
                    if level != "--interpret":
                        executable = "case" + level
                        module = executable + ".ll"
                        emit = ["kakoic", src.name, level, "--emit", "llvm-ir", "-o", module]
                        checked(src, level, emit)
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

    def test_nested_joins_and_policy_writes(self):
        self.exercise(POLICIES, policy_cases, count=216, kir_draws=3)

    def test_effect_order_and_failure(self):
        self.exercise(EFFECTS, effect_cases, count=5, kir_draws=7, seeded=True)


class FailureReporting(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.src = Path(directory.name) / "case.koi"
        self.src.write_text(EFFECTS, encoding="utf-8")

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
