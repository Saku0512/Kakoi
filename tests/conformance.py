"""Exercise the installed toolchain in isolated directories. No Coq required."""
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "proofs"))
from source_input import example, attack, programs


class Conformance(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="kakoi test ")
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.src = self.dir / "時計.koi"

    def cli(self, *args, status=0, env=None):
        result = subprocess.run(args, cwd=self.dir, capture_output=True,
                                env={**os.environ, **(env or {})}, timeout=30)
        self.assertEqual(result.returncode, status, (args, result.stderr))
        if status:
            self.assertEqual(result.stdout, b"")
            return result.stderr
        self.assertEqual(result.stderr, b"")
        return result.stdout

    def compare(self, src, expected):
        self.src.write_text(src, encoding="utf-8")
        for mode in [("--interpret",), ()]:
            self.assertEqual(self.cli("kakoi", "run", self.src, *mode), expected)

    def assert_rejected(self, src, status, code, token):
        data = src.encode()
        self.src.write_bytes(data)
        at = data.index(token.encode()) if token else len(data)
        span = f"{code} [bytes {at}..{at+len(token.encode())}]".encode()
        for action in ["check", "build", "run"]:
            with self.subTest(action=action, source=src):
                error = self.cli("kakoi", action, self.src, status=status)
                self.assertIn(span, error)
                self.assertFalse(self.src.with_suffix("").exists())

    def test_pattern_constraint(self):
        self.assert_rejected(
            'type ProductCode = string[pattern: /^[A-Z]{3}-[0-9]{4}$/];\n'
            'fn main() { let p: ProductCode = "ABC-1234"; }',
            3, "UnsupportedCore", "pattern")
        self.assert_rejected(
            'type T = string[pattern: /abc\n]; fn main() {}',
            1, "InvalidToken", "/abc")

    def test_contextual_syntax(self):
        self.assert_rejected("fn main(){ let x: int[bad] = 1; }",
                             1, "SyntaxError", "bad")
        self.assert_rejected("fn main(){ let x = 1 & 2; }",
                             1, "SyntaxError", "&")
        self.assert_rejected("type T = int[1..5] & int[3..8]; fn main(){}",
                             3, "UnsupportedCore", "&")

    def test_other_complete_spec_programs(self):
        status, ownership = programs()
        for source, code in [(status, b"UnsupportedCore"),
                             (ownership, b"UnsupportedExtension")]:
            with self.subTest(code=code):
                self.src.write_bytes(source)
                self.assertIn(code, self.cli("kakoi", "check", self.src, status=3))

    def test_parse_before_feature_and_entry_errors(self):
        self.assert_rejected("type T=string[pattern:/a/]", 1, "SyntaxError", "")
        self.assert_rejected("fn main(){if(true){print(1 & 2);}}",
                             1, "SyntaxError", "&")
        self.assert_rejected("fn main(x:int){if (true) {", 1, "SyntaxError", "")
        self.assert_rejected("fn main(){print(?int[bad]);}",
                             1, "SyntaxError", "bad")
        self.assert_rejected("fn main(){if(false){let n=odds{true};}}",
                             3, "UnsupportedExtension", "odds")

    @unittest.skipUnless(sys.platform.startswith("linux"), "requires Linux /dev/full")
    def test_cli_output_errors(self):
        for tool in ("kakoi", "kakoic"):
            for option in ("--help", "--version"):
                with self.subTest(tool=tool, option=option), open("/dev/full", "wb") as sink:
                    self.assertTrue(self.cli(tool, option).endswith(b"\n"))
                    result = subprocess.run([tool, option], cwd=self.dir, stdout=sink,
                                            stderr=subprocess.PIPE, timeout=30)
                    self.assertEqual(result.returncode, 5, result.stderr)
                    self.assertIn(b"os error 28", result.stderr)
                    self.assertNotIn(b"panicked", result.stderr)
            with self.subTest(tool=tool), open("/dev/full", "wb") as sink:
                result = subprocess.run([tool], cwd=self.dir, stdout=subprocess.PIPE,
                                        stderr=sink, timeout=30)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")

    def test_main_signature(self):
        self.assert_rejected("fn main( { }", 1, "SyntaxError", "{")
        self.assert_rejected("fn main() ->", 1, "SyntaxError", "")
        self.assert_rejected("fn main(x: int) {}", 1, "InvalidEntry", "main")

    @unittest.skipUnless(sys.platform.startswith("linux"), "requires Linux /dev/full")
    def test_output_errors(self):
        self.src.write_bytes(example())
        exe = self.dir / "linked-clock"
        self.cli("kakoi", "build", self.src, "-o", exe)
        for args in [(exe,), ("kakoi", "run", self.src),
                     ("kakoi", "run", self.src, "--interpret")]:
            with self.subTest(args=args), open("/dev/full", "wb") as sink:
                result = subprocess.run(args, cwd=self.dir, stdout=sink,
                                        stderr=subprocess.PIPE, timeout=30)
                self.assertEqual(result.returncode, 5, result.stderr)
                self.assertIn(b"Kakoi output error:", result.stderr)
                self.assertIn(b"os error 28", result.stderr)
            self.assertEqual(self.cli(*args), b"Saku 0\n")
        self.assert_rejected("fn main(){let n=;}", 1, "SyntaxError", ";")

    def test_closed_output_pipe(self):
        self.src.write_bytes(example())
        exe = self.src.with_suffix("")
        self.cli("kakoi", "build", self.src)
        for args in [(exe,), ("kakoi", "run", self.src),
                     ("kakoi", "run", self.src, "--interpret")]:
            with self.subTest(args=args):
                # Close the reader before starting the program to avoid a race.
                reader, writer = os.pipe()
                os.close(reader)
                with os.fdopen(writer, "wb") as sink:
                    result = subprocess.run(args, cwd=self.dir, stdout=sink,
                                            stderr=subprocess.PIPE, timeout=30)
                self.assertEqual(result.returncode, 5, result.stderr)
                self.assertIn(b"Kakoi output error:", result.stderr)
                self.assertIn(b"os error 32", result.stderr)

    def test_clock_and_artifacts(self):
        data = example()
        self.assertEqual((ROOT / "examples/clock.koi").read_bytes(), data)
        self.assertIn(data, (ROOT / "README.md").read_bytes())
        self.src.write_bytes(data)
        expected = b"Saku 0\n"
        self.cli("kakoi", "check", self.src)
        self.cli("kakoi", "build", self.src)
        self.assertEqual(self.cli(self.src.with_suffix("")), expected)
        self.assertEqual(self.cli("kakoi", "run", self.src), expected)
        self.assertEqual(self.cli("kakoi", "run", self.src, "--interpret"), expected)
        for kind, ext, required in [
            ("kir", ".kir", [b"Add ", b"Wrap ", b"print "]),
            ("llvm-ir", ".ll", [b"define i32 @main", b"call i64 @koi_v1_add",
                                b"call i64 @koi_v1_wrap"]),
            ("asm", ".s", [b"callq", b"koi_v1_add", b"koi_v1_wrap"]),
            ("obj", ".o", [b"\x7fELF", b"koi_v1_add", b"koi_v1_wrap"]),
        ]:
            self.cli("kakoic", self.src, "--emit", kind)
            content = self.src.with_suffix(ext).read_bytes()
            for pattern in required:
                self.assertIn(pattern, content)

    def test_exact_math(self):
        rng = random.Random(317)
        cases, results = [], []
        for _ in range(40):
            a = rng.randrange(-(1 << 256), 1 << 256)
            b = rng.choice((-1, 1)) * rng.randrange(1, 1 << 120)
            q = abs(a) // abs(b) * (-1 if a * b < 0 else 1)
            cases.append(f"print({a}*{b}, {a}/{b}, {a}%{b}, T({a}));")
            results.append(f"{a*b} {q} {a-q*b} {(a+17)%42-17}\n")
        self.compare("type T=int[-17..24]=>wrap;fn main(){" + "".join(cases) + "}",
                     "".join(results).encode())

    def test_policies(self):
        self.compare("""type H=int[0..23]=>wrap;
            fn main(){var h=H(23); print(h+1==24, base(h+1), h+1);
            h+=1; print(h); h-=1; print(h); h=-49; print(h); }""",
                     b"true 24 0\n0\n23\n23\n")

    def test_all_comparisons(self):
        self.compare("""fn main(){print(1==1,1!=2,2<1,3<=3,4>3,5>=6,!true);
                     print("a" < "あ", true>false);print();}""",
                     b"true true false true true false false\ntrue true\n\n")

    def test_unicode(self):
        self.compare(r'''fn main() {let s:string[len:2]="海\u{1F41A}";
                      print(s, "a\u{0}b", "\"\\", "");}''',
                     '海🐚 a\x00b "\\ \n'.encode())
        self.src.write_bytes(b"fn main(){\xff}")
        self.assertIn(b"InvalidEncoding [bytes 10..11]", self.cli(
            "kakoi", "check", self.src, status=1))

    def test_stale_binary_and_source_protection(self):
        self.src.write_bytes(example())
        exe = self.src.with_suffix("")
        self.cli("kakoi", "build", self.src, "-o", exe)
        self.cli("kakoi", "build", self.src, "-o", self.src, status=5)
        self.assertEqual(self.src.read_bytes(), example())
        for action in ["build", "run"]:
            self.cli("kakoi", action, self.src, env={"CC": "false"}, status=5)
        data = example().replace(b" => wrap", b"")
        self.src.write_bytes(data)
        start = data.index(b"hour +=")
        for action in ["check", "build", "run"]:
            diagnostic = self.cli("kakoi", action, self.src, status=1)
            self.assertIn(f"ConstraintViolation [bytes {start}..{start+4}]".encode(),
                          diagnostic)
            self.assertIn(b"24", diagnostic)
        self.assertEqual(self.cli(exe), b"Saku 0\n")
        self.assertFalse(list(self.dir.glob(".kakoi-*")))

    def test_distinct_failures(self):
        for data, code, status in [
            (b"fn main(){let x=;}", b"SyntaxError", 1),
            (example().replace(b'"Saku"', b'""'), b"ConstraintViolation", 1),
            (attack(), b"UnsupportedCore", 3),
            (b"fn main(){if(true){}}", b"UnsupportedCore", 3),
            (b"fn main(){let x=odds{true};}", b"UnsupportedExtension", 3),
            (b"fn main(){print(" + b"!" * 200 + b"true);}", b"ResourceLimit", 4)
        ]:
            self.src.write_bytes(data)
            self.assertIn(code, self.cli("kakoi", "check", self.src, status=status))
        self.cli("kakoi", "check", status=2)
        self.cli("kakoic", "--emit", "unknown", self.src, status=2)
        self.src.write_bytes(example())
        self.cli("kakoi", "run", self.src, status=5, env={"KAKOI_RUNTIME": "missing"})
        self.cli("kakoi", "run", self.src, status=5, env={"KAKOI_LLVM_BIN": "missing"})


if __name__ == "__main__":
    unittest.main()
