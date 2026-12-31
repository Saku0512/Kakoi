"""Exercise the installed toolchain in isolated directories. No Coq required."""
import json
from itertools import permutations
import os
from pathlib import Path
import random
import re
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

    def test_binary64_across_execution_engines(self):
        subnormal = "0." + "0" * 323 + "5"
        # Exactly halfway between the largest finite number and overflow.
        overflow = 2**1024 - 2**970
        largest_display = "17976931348623157" + "0" * 292 + ".0"
        halfway = "1.00000000000000011102230246251565404236316680908203125"
        next_halfway = "1.00000000000000033306690738754696212708950042724609375"
        self.src.write_text(f"""type Amount is float;
            fn show(x:float, y:float) {{
                let n:float=x/y;
                print(n,n==n,n!=n,n<n,n<=n,n>n,n>=n);
            }}
            fn product(a:float,b:float)->float {{return a*b-1.0;}}
            fn main() {{
                print({halfway},{next_halfway},1000000000000000.25);
                print({overflow - 1}.0,{overflow - 1}.0*2.0,9007199254740992.0+1.0);
                print(0.1+0.2,{subnormal},{subnormal}/2.0,-{subnormal}/2.0);
                print(float(base(Amount(-0.0))),0.0==-0.0,-0.0<0.0);
                show(0.0,0.0);show(1.0,-0.0);show(1.0,0.0);
                print(product(1.000000007450580596923828125,0.999999992549419403076171875));
            }}""", encoding="utf-8")
        expected = (f"1.0 1.0000000000000004 1000000000000000.2\n"
                    f"{largest_display} Infinity 9007199254740992.0\n"
                    f"0.30000000000000004 {subnormal} 0.0 -0.0\n"
                    "-0.0 true false\nNaN false true false false false false\n"
                    "-Infinity true false false true false true\n"
                    "Infinity true false false true false true\n0.0\n").encode()
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)

    def test_float_guards_preserve_reachable_values(self):
        self.src.write_text("""type One is float where value == float(1.0);
            fn inspect(x:float)->int {
                let nan:float=0.0/0.0;
                let mut zero:int=0;
                if(x<nan){return 1/zero;}
                if(x<x){return 1/zero;}
                if(1.0<=x){if(x<1.0){return 1/zero;}}
                if(1.0==x){if(x!=1.0){return 1/zero;}}
                if(x==0.0){
                    if(1.0/x==0.0){return 1/zero;}
                    if(1.0/x<0.0){return -1;}
                    return 1;
                }
                if(x!=x){if(x==1.0){return 1/zero;}return 3;}
                return 2;
            }
            fn main(){
                print(One(1.0),inspect(1.0),inspect(-0.0),inspect(0.0),inspect(0.0/0.0));
            }""", encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"1.0 2 -1 1 3\n")

    def test_bounded_float_array_equality_and_order(self):
        self.src.write_text("""type Unit is float[0.0..1.0];
            type Row is array<Unit>[unique:true,sorted:asc,len:2];
            fn main(){let row:Row=[Unit(0.0),Unit(1.0)];print(row);}""", encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"[0.0, 1.0]\n")

    def test_respawn_call_inside_expression_is_not_a_boundary_action(self):
        self.src.write_text("""type T is int[0..10]{overflow=>respawn(1)+2;};
            fn main(){print(T(11));}""", encoding="utf-8")
        error = json.loads(self.cli("kakoi", "check", self.src,
                                    "--diagnostic-format=json", status=1))
        self.assertEqual(error["code"], "UnknownName")
        self.assertEqual(error["message"], "unknown callee 'respawn'")
        self.assertEqual(error["related"], [])
        self.assertEqual(self.src.read_bytes()[error["span"]["start"]:error["span"]["end"]],
                         b"respawn")

    def test_binary64_diagnostics_across_execution_engines(self):
        for expr, code in [("float(1)", "WrongType"), ("int(1.0)", "WrongType"),
                           ("1.0+1", "InvalidOperation"), ("2.0%1.0", "InvalidOperation"),
                           (f"{2**1024 - 2**970}.0", "InvalidToken")]:
            self.src.write_text(f"fn main(){{print({expr});}}", encoding="utf-8")
            flags = ["--diagnostic-format=json"]
            expected = self.cli("kakoi", "check", self.src, *flags, status=1)
            self.assertEqual(json.loads(expected)["code"], code)
            for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
                with self.subTest(expr=expr, mode=mode):
                    self.assertEqual(self.cli("kakoi", "run", self.src, mode, *flags, status=1),
                                     expected)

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

    def test_excerpt_snapshots(self):
        # Source, byte position, header, rendered line and display-cell underline.
        for data, location, header, line, marks in [
            (b"fn main(){let mut hour:int[0..23]=24;}", "1:19",
             "ConstraintViolation [bytes 18..22]: 'hour' requires int[0..23], got value 24",
             "fn main(){let mut hour:int[0..23]=24;}", "                  ^^^^"),
            ('fn main(){print("海",bad);}'.encode(), "1:23",
             "UnknownName [bytes 22..25]: unknown value 'bad'",
             'fn main(){print("海",bad);}', "                     ^^^"),
            (b"fn main(){\r\n\tprint(missing);\r\n}", "2:8",
             "UnknownName [bytes 19..26]: unknown value 'missing'",
             "    print(missing);", "          ^^^^^^^"),
            (b"fn main(){\r\n", "2:1", "SyntaxError [bytes 12..12]: expected identifier", "", "^"),
            (b"fn main(){\xff}", "1:11",
             "InvalidEncoding [bytes 10..11]: expected UTF-8", "fn main(){�}", "          ^"),
            (b"fn main(){\x1b}", "1:11",
             "InvalidToken [bytes 10..11]: unexpected character", "fn main(){�}", "          ^"),
        ]:
            self.src.write_bytes(data)
            expected = f"{self.src}:{location}: {header}\n  | {line}\n  | {marks}\n".encode()
            for tool in [("kakoi", "check"), ("kakoic",)]:
                with self.subTest(data=data, tool=tool):
                    self.assertEqual(self.cli(*tool, self.src, status=1), expected)

    def test_phase_and_byte_order_permutations(self):
        # All ordered selections of four independent failures. The UTF-8
        # prefix makes character offsets observably different from byte spans.
        cases = [
            (b"print(1/0);", 6, "ZeroDivisor", b"/"),
            (b"print(notBound);", 4, "UnknownName", b"notBound"),
            (b"print(4%z);", 7, "ZeroDivisor", b"%"),
            (b"print(!1);", 5, "InvalidOperation", b"!"),
            (b"print(T);", 5, "InvalidOperation", b"T"),
            (b"let x:Q=1;", 4, "UnknownType", b"Q"),
            (b"let h:int[1]=7;", 6, "ConstraintViolation", b"h"),
        ]
        for rows in permutations(cases, 4):
            source = "type T is int;fn main(){let mut z:int=0;/*海🐚*/".encode()
            expected = []
            for stmt, phase, code, token in rows:
                start = len(source) + stmt.index(token)
                expected.append((phase, start, start + len(token), code))
                source += stmt
            self.src.write_bytes(source + b"}")
            raw = self.cli("kakoi", "check", self.src, "--diagnostic-format=json", status=1)
            actual = [(d["phase"], d["span"]["start"], d["span"]["end"], d["code"])
                      for d in map(json.loads, raw.splitlines())]
            self.assertEqual(actual, sorted(expected), source)

    def test_draw_check_and_emit_do_not_sample(self):
        self.src.write_text("fn main(){let x:int=?int[0..2];if(x>0){let y:int[1..2]=x;print(y);}}")
        flag = "--diagnostic-format=json"
        kir = self.src.with_suffix(".kir")
        outputs = []
        for stream in ("", "malformed", "0", "2"):
            env = {"KAKOI_TEST_RANKS": stream}
            self.assertEqual(self.cli("kakoi", "check", self.src, flag, env=env), b"")
            self.cli("kakoic", "--emit", "kir", self.src, flag, env=env)
            outputs.append(kir.read_bytes())
            kir.unlink()
        self.assertIn(b"draw", outputs[0])
        self.assertEqual(len(set(outputs)), 1)
        for mode in [("--interpret",), ()]:
            self.assertEqual(self.cli("kakoi", "run", self.src, flag, *mode,
                                      env={"KAKOI_TEST_RANKS": "2"}), b"2\n")

        # Even a supplied rank that would make the write succeed cannot
        # discharge the obligation to check the full domain.
        self.src.write_text("fn main(){let x:int=?int[0..2];let y:int[1..2]=x;}")
        tools = [("kakoi", "run"), ("kakoi", "run", "--interpret"),
                 ("kakoi", "build"), ("kakoic", "--emit", "kir")]
        for tool in [("kakoi", "check"), *tools]:
            d = json.loads(self.cli(*tool, self.src, flag, status=1,
                                    env={"KAKOI_TEST_RANKS": "2"}))
            self.assertEqual((d["code"], d["phase"]), ("MissingEvidence", 7))
            self.assertEqual(d["evidence"], {"destination": "y", "expected": "int[1..2]",
                                             "actual": "int[0..2]"})
        self.assertEqual(list(self.dir.iterdir()), [self.src])

    def test_draw_diagnostics(self):
        self.assert_rejected("type A is int[1..6];type B is int[1..6];fn main(){let x:B=?A;}",
                             1, "WrongType", "x")
        self.assert_rejected("fn main(){print(?int);}", 1, "InvalidDomain", "?")
        self.assert_rejected("fn main(){print(?int[2..1]);}", 1, "InvalidDomain", "?")
        self.assert_rejected("fn main(){print(1/?int[0]);}", 1, "ZeroDivisor", "/")

    def test_counted_and_character_draws(self):
        self.src.write_text("fn main(){print(1?bool,?char['a'..'z']);}")
        for mode in [("--interpret",), ()]:
            self.assertEqual(self.cli("kakoi", "run", self.src, *mode,
                                      env={"KAKOI_TEST_RANKS": "1,2"}), b"[true] c\n")

    def test_draw_runtime_json(self):
        self.src.write_text('fn main(){print(42);print("partial",6/?int[0..2],?bool);}')
        for stream, code, flags in [
            ("1", "ChoiceExhausted", ()), ("1,2", "InvalidRank", ()),
            ("0,invalid", "ZeroDivisor", ()),
            ("invalid", "ZeroDivisor", ("--seed", "18446744073709551615")),
        ]:
            for mode in [("--interpret",), ()]:
                with self.subTest(stream=stream, mode=mode, flags=flags):
                    args = ["kakoi", "run", self.src, *flags, "--diagnostic-format=json", *mode]
                    p = subprocess.run(args, cwd=self.dir, capture_output=True, timeout=30,
                                       env={**os.environ, "KAKOI_TEST_RANKS": stream})
                    self.assertEqual((p.returncode, p.stdout), (1, b"42\n"), p.stderr)
                    self.assertEqual(json.loads(p.stderr), {
                        "version": 1, "severity": "error", "code": "DriverError",
                        "message": f"Kakoi runtime error: {code}", "file": str(self.src),
                        "phase": None, "span": None, "related": [], "evidence": None,
                    })

    def test_ranked_diagnostics(self):
        self.src.write_text('fn main(){\nprint("貝",missing);\nif(false){print(1/0);}\n'
                            'for(i in int[5..6]){for(j in int[1..2]){\nlet x:int[0..6]=i+j;\n}}\n}\n')
        expected = f"""{self.src}:2:13: UnknownName [bytes 23..30]: unknown value 'missing'
  | print("貝",missing);
  |            ^^^^^^^
{self.src}:3:18: ZeroDivisor [bytes 50..51]: division or remainder by zero
  | if(false){{print(1/0);}}
  |                  ^
{self.src}:5:5: ConstraintViolation [bytes 101..102]: 'x' requires int[0..6], got value 7
  | let x:int[0..6]=i+j;
  |     ^
  = 5:5: zero-based loop ranks [0, 1]
"""
        for tool in [("kakoi", "check"), ("kakoic", "--emit", "kir")]:
            self.assertEqual(self.cli(*tool, self.src, status=1), expected.encode())
            raw = self.cli(*tool, self.src, "--diagnostic-format=json", status=1)
            rows = list(map(json.loads, raw.splitlines()))
            self.assertEqual([(d["version"], d["phase"], d["code"], d["span"]) for d in rows], [
                (1, 4, "UnknownName", {"start": 23, "end": 30}),
                (1, 6, "ZeroDivisor", {"start": 50, "end": 51}),
                (1, 7, "ConstraintViolation", {"start": 101, "end": 102}),
            ])
            self.assertEqual([d["related"] for d in rows], [[], [], [
                {"span": rows[2]["span"], "message": "zero-based loop ranks [0, 1]"}]])
        self.assertEqual(list(self.dir.iterdir()), [self.src])

    def test_ordered_json_diagnostics(self):
        flag = "--diagnostic-format=json"
        self.src.write_bytes(b"fn main(){let x:int[1]=2; let y:int=x; print(1/0, absent);}")
        expected = None
        for args in [("kakoi", "check"), ("kakoi", "build"), ("kakoi", "run"),
                     ("kakoi", "run", "--interpret"), ("kakoic", "--emit", "kir")]:
            with self.subTest(args=args):
                data = self.cli(*args, self.src, flag, status=1)
                if expected is None:
                    expected = data
                self.assertEqual(expected, data)
                self.assertTrue(data.endswith(b"\n"))
                records = [json.loads(line) for line in data.split(b"\n")[:-1]]
                self.assertEqual([(d["phase"], d["code"]) for d in records],
                                 [(4, "UnknownName"), (6, "ConstraintViolation"), (6, "ZeroDivisor")])
                for d in records:
                    self.assertEqual((d["version"], d["severity"], d["file"], d["related"]),
                                     (1, "error", str(self.src), []))
                    self.assertTrue(d["message"])
                self.assertEqual(records[1]["span"], {"start": 14, "end": 15})
                self.assertEqual(records[1]["evidence"],
                                 {"destination": "x", "expected": "int[1..1]", "actual": "2"})
                self.assertEqual(list(self.dir.iterdir()), [self.src])

    def test_json_framing_and_status(self):
        flag = "--diagnostic-format=json"
        self.src = self.dir / '貝"\\\n.koi'
        for tool in [("kakoi", "check"), ("kakoic",)]:
            for data, status, code in [
                (b"\xe3\x80", 1, "InvalidEncoding"),
                (b"fn main(){let x:int=1;x=2;}", 1, "NotMutable"),
                (b"type T is int[1..3]{overflow=>random;};fn main(){}", 3, "UnsupportedCore"),
                (b"fn main(){print(odds{true});}", 3, "UnsupportedExtension"),
                (b"fn main(){print(" + b"!"*100 + b"true);}", 4, "ResourceLimit"),
            ]:
                with self.subTest(tool=tool, code=code):
                    self.src.write_bytes(data)
                    raw = self.cli(*tool, flag, self.src, status=status)
                    self.assertEqual(raw.count(b"\n"), 1)
                    d = json.loads(raw)
                    self.assertEqual((d["code"], d["file"]), (code, str(self.src)))
                    if code == "InvalidEncoding":
                        self.assertEqual(d["span"], {"start": 0, "end": 2})
                    if code == "NotMutable":
                        self.assertEqual(d["related"][0]["span"], {"start": 14, "end": 15})
        self.src.write_bytes(example())
        self.assertEqual(self.cli("kakoi", flag, "check", self.src), b"")
        self.assertEqual(self.cli("kakoic", self.src, flag, "--emit", "kir"), b"")
        for mode in [(), ("--interpret",)]:
            self.assertEqual(self.cli("kakoi", "run", self.src, flag, *mode), b"Saku 0\n")
            with open("/dev/full", "wb") as sink:
                r = subprocess.run(["kakoi", "run", self.src, flag, *mode], stdout=sink,
                                   stderr=subprocess.PIPE, timeout=30, cwd=self.dir)
                self.assertEqual(r.returncode, 5)
                self.assertEqual(json.loads(r.stderr)["code"], "DriverError")
        self.assertEqual(json.loads(self.cli("kakoi", flag, "check", status=2))["code"], "UsageError")
        self.assertEqual(json.loads(self.cli("kakoic", flag, "missing", status=5))["code"], "DriverError")

    def test_json_usage_is_independent_of_flag_order(self):
        flag = "--diagnostic-format=json"
        for args in [("kakoi", "check", "--unknown", flag), ("kakoi", "bad", flag),
                     ("kakoic", "--emit", "unknown", flag), ("kakoic", flag, flag),
                     ("kakoic", "--emit", flag, "kir", self.src)]:
            with self.subTest(args=args):
                self.assertEqual(json.loads(self.cli(*args, status=2))["code"], "UsageError")
        # An option operand that happens to equal the flag is still a filename.
        self.src.write_bytes(example())
        self.cli("kakoic", self.src, "--emit", "kir", "-o", flag)
        self.assertTrue((self.dir / flag).is_file())
        for tool in [("kakoi", "build"), ("kakoic",)]:
            raw = self.cli(*tool, "missing", "-o", flag, status=5)
            self.assertTrue(raw.startswith(b"missing:"), raw)

    def test_seed_usage_before_file_access(self):
        # No source exists. Bad arguments must fail before opening it.
        flag = "--diagnostic-format=json"
        run = ("kakoi", "run", self.src)
        invalid = ["", "+1", "-1", "-0", " 1", "1 ", "1.0", "1_0", "0x10", "１",
                   "18446744073709551616", b"\xff"]
        cases = [(*run, "--seed", value, flag) for value in invalid]
        cases.extend([
            (*run, flag, "--seed"), (*run, "--seed", flag), (*run, "--seed=1", flag),
            (*run, "--seed", "0", "--seed", "0", flag),
            (*run, "--seed", "-o", flag),
            (*run, "--interpret", "--seed", "1", "-O0", flag),
            ("kakoi", "--seed", "1", "run", self.src, flag),
            ("kakoi", "check", self.src, "--seed", "1", flag),
            ("kakoi", "build", "--seed", "1", self.src, flag),
            ("kakoi", "doctor", "--seed", "1", flag),
            ("kakoic", self.src, "--seed", "1", flag),
        ])
        for args in cases:
            with self.subTest(args=args):
                self.assertEqual(json.loads(self.cli(*args, status=2))["code"], "UsageError")
        self.assertIn(b"--seed", self.cli(*run, "--seed", status=2))
        self.assertIn(b"--seed", self.cli("kakoi", "--help"))
        self.assertEqual(list(self.dir.iterdir()), [])

    def test_seed_option_bytes_are_not_a_source_path(self):
        # Invalid UTF-8 must not turn an option into a runnable input.
        name = b"--seed=\xff"
        (self.dir / os.fsdecode(name)).write_bytes(example())
        for args in [(), ("--seed", "1")]:
            with self.subTest(args=args):
                raw = self.cli("kakoi", "run", "--interpret", *args, name,
                               "--diagnostic-format=json", status=2)
                self.assertEqual(json.loads(raw)["code"], "UsageError")
        # Explicit paths still accept arbitrary Unix filename bytes.
        self.assertEqual(self.cli("kakoi", "run", b"./" + name, "--interpret", "--seed", "1"),
                         b"Saku 0\n")

    def test_plain_text_diagnostics_are_single_line_safe(self):
        for tool in [("kakoi", "check"), ("kakoic",)]:
            with self.subTest(tool=tool):
                path = "file\x1b[31m\n\u202e.koi"
                message = self.cli(*tool, path, status=5).decode()
                self.assertEqual(len(message.splitlines()), 1)
                self.assertNotIn("\x1b", message)
                self.assertNotIn("\u202e", message)
                self.src.write_text('fn main(){print("\u202e\u2028",bad);}', encoding="utf-8")
                error = self.cli(*tool, self.src, status=1).decode()
                self.assertEqual(len(error.splitlines()), 3)
                self.assertNotIn("\u202e", error)

    def test_invalid_byte_excerpt_stays_bounded(self):
        self.src.write_bytes(b"fn main(){" + b"\x80" * 16000)
        for tool in [("kakoi", "check"), ("kakoic",)]:
            with self.subTest(tool=tool):
                error = self.cli(*tool, self.src, status=1)
                self.assertIn(b"InvalidEncoding [bytes 10..11]", error)
                self.assertLess(len(error), 1024)
                self.assertTrue(error.endswith(b"  |           ^\n"))

    def test_scalar_oracle_rejects_partial_or_malformed_reports(self):
        from scalar import verify
        from scalar_cases import CASES
        from unittest.mock import patch

        case = next(c for c in CASES if c.name == "phase-order")

        def record(phase, code, start, end):
            return dict(version=1, severity="error", code=code, file=self.src.name,
                        phase=phase, span=dict(start=start, end=end), message="error",
                        related=[], evidence=None)

        first = record(4, "UnknownName", 27, 34)
        second = record(6, "ZeroDivisor", 17, 18)

        def check(*rows, terminator=b"\n"):
            raw = b"\n".join(json.dumps(row).encode() for row in rows) + terminator
            result = subprocess.CompletedProcess([], 1, b"", raw)
            with patch("scalar.subprocess.run", return_value=result):
                return verify(case, self.src)

        self.assertIsNone(check(first, second))
        for rows in [(first,), (first, first), (second, first), (first, second, second),
                     (first, dict(second, phase=7)), (dict(first, version=2), second),
                     (first, dict(second, span={"start": True, "end": 18}))]:
            with self.subTest(rows=rows):
                self.assertIsNotNone(check(*rows))
        self.assertIsNotNone(check(first, second, terminator=b""))

    def test_executable_inventory_rejects_drift(self):
        from dataclasses import replace
        from unittest.mock import patch
        import scalar

        cases = {case.name: case for case in scalar.inventory()}
        good = cases["integer-draw-positive"]
        bad = cases["loop-diagnostics-negative"]
        rows = list(scalar.expanded())
        for changed in [rows[:-1], rows + [rows[0]],
                        [replace(c, seed=0) if c == good else c for c in rows],
                        [replace(c, stdout=b"") if c == good else c for c in rows]]:
            with patch.object(scalar, "expanded", return_value=changed), self.assertRaises(ValueError):
                scalar.inventory()

        # Simulate a checker silently accepting a rejection, or one engine
        # disagreeing with the expected bytes. Neither can earn a pass.
        success = subprocess.CompletedProcess([], 0, b"", b"")
        output = subprocess.CompletedProcess([], 0, good.stdout, b"")
        for case, results, stage in [(bad, [success], "compiler"),
                                     (good, [success, success], "interpreter"),
                                     (good, [success, output, success], "native")]:
            with self.subTest(stage=stage), patch("scalar.subprocess.run", side_effect=results):
                self.assertEqual(scalar.verify(case, self.src)[0], stage)
        self.assertIsNone(scalar.verify(bad, self.src))
        self.assertEqual(scalar.verify(replace(bad, loop_rank=(1, 0)), self.src)[0], "driver")

        # A correct first note does not excuse a contradictory second rank.
        report = self.cli("kakoi", "check", self.src, "--diagnostic-format=json", status=1)
        self.assertEqual(scalar.diagnostics(report, str(self.src), len(bad.source), bad.loop_rank),
                         bad.diagnostics)
        row = json.loads(report)
        row["related"].append(dict(row["related"][0], message="zero-based loop ranks [1, 0]"))
        with self.assertRaises(ValueError):
            scalar.diagnostics(json.dumps(row).encode() + b"\n", str(self.src),
                               len(bad.source), bad.loop_rank)

    def test_pattern_constraint(self):
        self.compare(
            'type ProductCode is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];\n'
            'fn main() { let p: ProductCode = "ABC-1234"; print(p); }',
            b"ABC-1234\n")
        self.assert_rejected(
            'type ProductCode is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];\n'
            'fn main() { let invalidName: ProductCode = "bad"; }',
            1, "ConstraintViolation", "invalidName")
        self.assert_rejected(
            'type T is string[pattern: /abc\n]; fn main() {}',
            1, "InvalidToken", "/abc")

    def test_reservation_examples_and_diagnostics(self):
        examples = ROOT / "examples"
        accepted = examples / "reservation.koi"
        expected = (
            b"confirmed 101 7 Saku 540 600\n"
            b"accepted 101 7 Saku 540 600\n"
            b"rejected\n"
            b"rejected\n"
        )
        for mode in (("--interpret",), ()):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", accepted, *mode), expected)

        rejected = {
            "reservation-reversed.koi": (
                "ConstraintViolation", (b"reservation",), (b"reservation",),
            ),
            "reservation-empty.koi": (
                "ConstraintViolation", (b"reservation",), (b"reservation",),
            ),
            # This source also reverses the interval; the field failure must win.
            "reservation-name.koi": (
                "ConstraintViolation", (b'""',), (b'""',),
            ),
            "reservation-swapped-ids.koi": (
                "WrongType", (b"UserId(7)", b"RoomId(101)"),
                (b"UserId(7)", b"RoomId(101)"),
            ),
        }
        flag = "--diagnostic-format=json"
        for name, (code, executable_tokens, declaration_tokens) in rejected.items():
            source = examples / "rejected" / name
            data = source.read_bytes()
            decisions = []
            for declarations in ((), ("--declarations",)):
                with self.subTest(name=name, declarations=declarations):
                    tokens = declaration_tokens if declarations else executable_tokens
                    raw = self.cli("kakoi", "check", *declarations, source, flag, status=1)
                    records = [json.loads(line) for line in raw.splitlines()]
                    self.assertEqual([record["code"] for record in records], [code] * len(tokens))
                    self.assertEqual([
                        data[record["span"]["start"]:record["span"]["end"]]
                        for record in records
                    ], list(tokens))
                    localized = self.cli(
                        "kakoi", "check", *declarations, source, "--lang", "ja", flag,
                        status=1,
                    )
                    self.assertEqual(localized, raw)
                    decisions.append([
                        (record["code"], record["span"]) for record in records
                    ])
            self.assertEqual(decisions[0][0], decisions[1][0])

    def test_string_character_domains_across_execution_engines(self):
        self.src.write_text(r'''type Allowed is (char['a'..'z'] | char['猫'|'🌙']) \ char['q'];
type Name is string[chars:Allowed];
fn valid(s:string)->bool{return s in Name;}
fn main(){print(valid(""),valid("猫🌙"),valid("abc"),valid("q"),valid("é"),valid("é"));}''', encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 b"true true true false false false\n")

    def test_pattern_matching_across_execution_engines(self):
        self.src.write_text(r'''type S is string[len:1..3,pattern:/(a|ab)b/];
fn valid(s:string)->bool{return s in S;}
fn main(){print(valid("ab"),valid("abb"),valid("a"),valid("xabb"),"🌙\n" in string[pattern:/^..$/]);}''', encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 b"true true false false true\n")
        self.src.write_text(r'''type S is string[bytes:1,pattern:/a{999999999999999999999}/];
fn valid(s:string)->bool{return s in S;}
fn main(){print(valid("xx"));}''', encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(short_circuit=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"false\n")
        self.src.write_text(r'''type S is string[pattern:/a{999999999999999999999}/];
type R is struct {a:int[0];z:S;};
fn valid(a:int,z:string)->bool{return {a:a,z:z} in R;}
fn main(){print(valid(1,"a"));}''', encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(record_short_circuit=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"false\n")
        self.src.write_text(r'''type S is string[pattern:/a{999999999999999999999}/];
fn valid(s:string)->bool{return s in S;}
fn main(){print(valid("a"));}''', encoding="utf-8")
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(limit=mode):
                self.assertIn(b"ResourceLimit", self.cli("kakoi", "run", self.src, mode, status=4))

    def test_contextual_syntax(self):
        self.assert_rejected("fn main(){ let x: int[bad] = 1; }",
                             1, "SyntaxError", "bad")
        self.assert_rejected("fn main(){ let x: int = 1 & 2; }",
                             1, "SyntaxError", "&")
        self.compare("type T is int[1..5] & int[3..8]; fn main(){print(T::size);}", b"3\n")

    def test_domain_diagnostics(self):
        for src, code, token in [
            ("type T is int[1..0];fn main(){print(T::max);}", "InvalidDomain", "max"),
            ("type T is int[1|3];fn main(){let hole:T=2;}", "ConstraintViolation", "hole"),
            ("fn main(){print(int::size);}", "InvalidDomain", "size"),
            ("fn main(){print(0 in Absent);}", "UnknownType", "Absent"),
            ("type T is int[1];fn main(){print(T::count);}", "SyntaxError", "count"),
            ("type T is int[1];fn main(){let bad:int=T::min;}", "WrongType", "bad"),
            ("type T is int[1]|string;fn main(){}", "WrongType", "|"),
        ]:
            with self.subTest(src=src):
                self.assert_rejected(src, 1, code, token)

    def test_domain_recovery_and_work_limits(self):
        for src, code, token in [
            ("fn main(){print(void::size);}", "InvalidDeclaration", "void"),
            ("type T is int[1|true];fn main(){}", "InvalidDeclaration", "[1|true]"),
            ("fn main(){print(lost in bool|bool);}", "UnknownName", "lost"),
            ("fn main(){print(1 in char|Missing);}", "UnknownType", "Missing"),
        ]:
            self.assert_rejected(src, 1, code, token)
        points = "|".join(str(2*n) for n in range(1024))
        prefix = f"type T is int[{points}];fn main(){{"
        queries = "print(T::size);" * 520
        for first, status, code in [("", 4, "ResourceLimit"), ("print(bad);", 1, "UnknownName")]:
            self.src.write_text(prefix + first + queries + "print(1/0);}", encoding="utf-8")
            raw = self.cli("kakoi", "check", self.src, "--diagnostic-format=json", status=status)
            self.assertEqual(len(raw.splitlines()), 1)
            self.assertEqual(json.loads(raw)["code"], code)

    def test_other_complete_spec_programs(self):
        status, ownership = programs()
        self.src.write_bytes(status)
        self.cli("kakoi", "check", self.src)
        self.assertEqual(self.cli("kakoi", "run", self.src), b"7\n2\n")
        with self.subTest(code=b"UnsupportedExtension"):
            self.src.write_bytes(ownership)
            self.assertIn(
                b"UnsupportedExtension",
                self.cli("kakoi", "check", self.src, status=3),
            )

    def test_enum_execution_matches_interpreter_at_all_optimization_levels(self):
        self.src.write_text(
            "type Coin is enum {Heads,Tails};type Alias is Coin;"
            "type Box is struct {coin:Coin;};"
            "fn identity(value:Coin)->Coin{return value;}"
            "fn main(){let coin:Coin=identity(Coin.Heads);"
            "let box:Box={coin:coin};"
            "print(coin,coin==Coin.Heads,coin in Alias,Alias::size,box.coin);}",
            encoding="utf-8",
        )
        expected = b"Heads true true 2 Heads\n"
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)

        self.src.write_text(
            "type Coin is enum {Heads,Tails};fn main(){print(Coin.Unknown);}",
            encoding="utf-8",
        )
        diagnostics = [
            self.cli(
                "kakoi", "run", self.src, mode, "--diagnostic-format=json", status=1
            )
            for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3")
        ]
        self.assertTrue(all(
            json.loads(diagnostic)["code"] == "UnknownName" for diagnostic in diagnostics
        ))
        self.assertTrue(all(diagnostic == diagnostics[0] for diagnostic in diagnostics[1:]))

    def test_parse_before_feature_and_entry_errors(self):
        self.assert_rejected("type T is string[pattern:/a/]", 1, "SyntaxError", "")
        self.assert_rejected("fn main(){if(true){print(1 & 2);}}",
                             1, "SyntaxError", "&")
        self.assert_rejected("fn main(x:int){if (true) {", 1, "SyntaxError", "")
        self.assert_rejected("fn main(){print(?int[bad]);}",
                             1, "SyntaxError", "bad")
        self.assert_rejected("fn main(){if(false){let n:int=odds{true};}}",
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
        self.assert_rejected("fn main(){let n:int=;}", 1, "SyntaxError", ";")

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
            ("llvm-ir", ".ll", [b"define i32 @main", b"add i8", b"srem i128"]),
            ("asm", ".s", [b"callq", b"koi_v1_i64"]),
            ("obj", ".o", [b"\x7fELF", b"koi_v1_i64"]),
        ]:
            self.cli("kakoic", self.src, "--emit", kind)
            content = self.src.with_suffix(ext).read_bytes()
            for pattern in required:
                self.assertIn(pattern, content)

    def test_scalar_tutorial(self):
        # A single edit connects each rejection to a complete runnable file.
        # Pin stdout and the offending UTF-8 token independently of the guide.
        rows = [
            ("wrap", b"0\n23\n", "int => wrap", "int[0..23] => wrap",
             5, "InvalidPolicy", 20, "wrap"),
            ("strict", b"100\n", "percent += 2", "percent += 1",
             7, "ConstraintViolation", 55, "percent"),
            ("nominal", b"42 42\n", "TargetId(source)", "TargetId(base(source))",
             5, "WrongType", 149, "source"),
            ("big-int", b"18446744073709551617 36893488147419103232 9223372036854775808\n",
             "n / 0", "n / 2", 6, "ZeroDivisor", 77, "/"),
            ("unicode", "海🐚 e\u0301\n".encode(), "accent: string[len:1]", "accent: string[len:2]",
             6, "ConstraintViolation", 62, "accent"),
        ]
        samples = ROOT / "examples/scalars"
        expected_files = {folder + row[0] + ".koi" for row in rows for folder in ("", "rejected/")}
        actual_files = {p.relative_to(samples).as_posix() for p in samples.rglob("*.koi")}
        self.assertEqual(actual_files, expected_files)
        guide = (ROOT / "docs/tutorial.md").read_text("utf-8")
        sections = re.split(r"^## [0-9]+\. ", guide, flags=re.M)[1:]
        self.assertEqual(len(sections), len(rows))
        readmes = [(ROOT / file).read_text("utf-8") for file in ("README.md", "README.ja.md")]
        for name, output, before, after, phase, code, start, token in rows:
            with self.subTest(example=name):
                good = samples / (name + ".koi")
                bad = samples / "rejected" / good.name
                source = bad.read_bytes()
                self.assertEqual(source.count(before.encode()), 1)
                self.assertEqual(source.replace(before.encode(), after.encode()), good.read_bytes())
                self.cli("kakoi", "check", good)
                for mode in ("--interpret", "-O0", "-O3"):
                    self.assertEqual(self.cli("kakoi", "run", good, mode), output)
                end = start + len(token.encode())
                self.assertEqual(source[start:end], token.encode())
                out = self.dir / "rejected"
                for tool, *args in [("kakoi", "check"), ("kakoi", "run", "--interpret"),
                                    ("kakoi", "run", "-O3"), ("kakoi", "build", "-o", out),
                                    ("kakoic", "--emit", "kir", "-o", out)]:
                    raw = self.cli(tool, *args, bad, "--diagnostic-format=json", status=1)
                    record = json.loads(raw)
                    self.assertEqual((record["file"], record["code"], record["phase"], record["span"]),
                                     (str(bad), code, phase, {"start": start, "end": end}))
                    if name == "strict":
                        self.assertEqual(record["evidence"], {
                            "destination": "percent", "expected": "int[0..100]", "actual": "101"})
                    self.assertFalse(out.exists())
                text = self.cli("kakoi", "check", bad, status=1)
                self.assertIn(f"{code} [bytes {start}..{end}]".encode(), text)
                link = f"examples/scalars/rejected/{name}.koi"
                runnable = f"examples/scalars/{name}.koi"
                for page in readmes:
                    rows_for_example = [line for line in page.splitlines() if f"]({runnable})" in line]
                    self.assertEqual(len(rows_for_example), 1)
                    self.assertIn(f"[`{code}`]({link})", rows_for_example[0])
                matches = [s for s in sections if f"](../{link})" in s]
                self.assertEqual(len(matches), 1)
                section = matches[0]
                for expected in (f"](../{runnable})", f"`{before}`", f"`{after}`"):
                    self.assertIn(expected, section)
                blocks = re.findall(r"^```text\n(.*?)^```$", section, re.M | re.S)
                expected_blocks = [output.decode()]
                if name == "strict":
                    message = text.decode().splitlines()[0]
                    expected_blocks.insert(0, message[message.index(code):] + "\n")
                else:
                    self.assertIn(f"`{code}` at bytes `{start}..{end}`", section)
                self.assertEqual(blocks, expected_blocks)

    def test_tutorial_links_and_quick_start(self):
        clock = ["sh scripts/install.sh", 'export PATH="$HOME/.local/bin:$PATH"', "kakoi doctor",
                 "kakoi check examples/clock.koi", "kakoi build examples/clock.koi -o clock",
                 "./clock", "kakoi run examples/clock.koi"]
        wrap = ["kakoi run examples/scalars/wrap.koi --interpret",
                "kakoi run examples/scalars/wrap.koi -O3"]
        rejected = "kakoi check examples/scalars/rejected/strict.koi"
        pages = []
        for file in ("README.md", "README.ja.md"):
            page = (ROOT / file).read_text("utf-8")
            for link in ("docs/tutorial.md", "CONTRIBUTING.md", "CHANGELOG.md", "LICENSE",
                         "THIRD_PARTY_NOTICES.md"):
                self.assertIn(f"]({link})", page, file)
                self.assertTrue((ROOT / link).is_file(), link)
            self.assertIn(example().decode(), page)
            blocks = re.findall(r"^```sh\n(.*?)^```$", page, re.M | re.S)
            pages.append(blocks)
            self.assertEqual([block.splitlines() for block in blocks[:2]],
                             [clock, [*wrap, rejected]], file)
        self.assertEqual(pages[0], pages[1])
        tutorial = (ROOT / "docs/tutorial.md").read_text("utf-8")
        commands = [line for line in tutorial.splitlines() if line.startswith("kakoi ")]
        self.assertEqual(commands, ["kakoi check examples/scalars/wrap.koi", *wrap, rejected,
                                    "kakoi run examples/scalars/strict.koi"])

    def test_exact_math(self):
        rng = random.Random(317)
        cases, results = [], []
        for _ in range(40):
            a = rng.randrange(-(1 << 256), 1 << 256)
            b = rng.choice((-1, 1)) * rng.randrange(1, 1 << 120)
            q = abs(a) // abs(b) * (-1 if a * b < 0 else 1)
            cases.append(f"print({a}*{b}, {a}/{b}, {a}%{b}, T({a}));")
            results.append(f"{a*b} {q} {a-q*b} {(a+17)%42-17}\n")
        self.compare("type T is int[-17..24]=>wrap;fn main(){" + "".join(cases) + "}",
                     "".join(results).encode())

    def test_policies(self):
        self.compare("""type H is int[0..23]=>wrap;
            fn main(){let mut h:H=H(23); print(h+1==24, base(h+1), h+1);
            h+=1; print(h); h-=1; print(h); h=-49; print(h); }""",
                     b"true 24 0\n0\n23\n23\n")

    def test_all_comparisons(self):
        self.compare("""fn main(){print(1==1,1!=2,2<1,3<=3,4>3,5>=6,!true);
                     print("a" < "あ", true>false);print();}""",
                     b"true true false true true false false\ntrue true\n\n")

    def test_unicode_declaration_errors_and_feature_gaps(self):
        for source, status, code, token in [
            ("type T is C['あ'..'ん' step 2];type C is char;fn main(){}",
             1, "InvalidDeclaration", "step"),
            ("type T is char[1..];fn main(){}", 1, "InvalidDeclaration", "[1..]"),
            ("type S is string[bytes:..-1];fn main(){}", 1, "InvalidDeclaration", "[bytes:..-1]"),
            ("type S is string[len:1..4 step 0];fn main(){}", 1, "InvalidDeclaration", "step"),
            ("type S is string[bytes:1..4 step 2];fn main(){}", 3, "UnsupportedCore", "bytes"),
        ]:
            with self.subTest(source=source):
                self.assert_rejected(source, status, code, token)
        self.compare(
            "fn main(){print('あ' in char['あ'..], 'あ' in char('あ'..]);}",
            b"true false\n",
        )

    def test_finite_loop_diagnostics(self):
        self.assert_rejected("fn main(){for(i in int){}}", 1, "InvalidDomain", "for")
        self.assert_rejected("type All is int;fn main(){for(i in All[..1]){}}",
                             1, "InvalidDomain", "for")
        self.assert_rejected("fn main(){for(i in bool){print(i+1);}}",
                             1, "InvalidOperation", "+")
        self.assert_rejected("fn main(){let mut x:int=?int[0..1];for(i in int[1..3]){let y:int[1..2]=i;}}",
                             1, "ConstraintViolation", "y")
        self.compare("fn main(){for(i in int[1..9 step 2]){print(i);}}",
                     b"1\n3\n5\n7\n9\n")
        self.assert_rejected("fn main(){for(i in int[0..65536]){let x:int=i;}}",
                             4, "ResourceLimit", "for")
        data = 'fn main(){print("貝");let mut x:int[0..3]=0;for(i in int[1..4]){x+=1;}}'.encode()
        self.src.write_bytes(data)
        pos = data.index(b"x+=")
        for tool in [("kakoi", "check"), ("kakoic",)]:
            record = json.loads(self.cli(*tool, "--diagnostic-format=json", self.src, status=1))
            self.assertEqual((record["phase"], record["code"], record["span"]),
                             (7, "ConstraintViolation", {"start": pos, "end": pos+1}))
            self.assertEqual(record["evidence"]["actual"], "4")

    def test_unicode_diagnostic_bytes(self):
        for source, code, phase, token in [
            (r"fn main(){print('海','\u{日}');}", "InvalidToken", 1, r"'\u{日"),
            (r"fn main(){print('海','\u{12345678}');}", "InvalidToken", 1, r"'\u{1234567"),
            ("fn main(){print('海','猫犬');}", "InvalidToken", 1, "'猫犬'"),
            (r"fn main(){print('海','\u{dfff}');}", "InvalidToken", 1, r"'\u{dfff}"),
            ("fn main(){let mut c:char['猫']='猫';c='犬';}", "ConstraintViolation", 6, "c"),
            ('fn main(){let x:string[bytes:1]="猫";}', "ConstraintViolation", 6, "x"),
            ('fn main(){let file:string[suffix:".koi"]="猫.KOI";}', "ConstraintViolation", 6, "file"),
            ('fn main(){print("海" in char);}', "WrongType", 5, "in"),
            ('type Name is string[prefix:"猫",prefix:"海"];fn main(){}',
             "InvalidDeclaration", 4, "prefix"),
        ]:
            data = source.encode()
            pos = data.rindex(token.encode())
            self.src.write_bytes(data)
            for tool in [("kakoi", "check"), ("kakoic",)]:
                result = json.loads(self.cli(*tool, self.src, "--diagnostic-format=json", status=1))
                self.assertEqual((result["code"], result["phase"], result["span"]),
                                 (code, phase, {"start": pos, "end": pos+len(token.encode())}))
                self.assertEqual(result["file"], str(self.src))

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
            (b"fn main(){let x:int=;}", b"SyntaxError", 1),
            (example().replace(b'"Saku"', b'""'), b"ConstraintViolation", 1),
            (b"type T is int[1..3]{overflow=>random;};fn main(){}", b"UnsupportedCore", 3),
            (b"fn main(){let x:int=odds{true};}", b"UnsupportedExtension", 3),
            (b"fn main(){print(" + b"!" * 200 + b"true);}", b"ResourceLimit", 4)
        ]:
            self.src.write_bytes(data)
            self.assertIn(code, self.cli("kakoi", "check", self.src, status=status))
        self.cli("kakoi", "check", status=2)
        self.cli("kakoic", "--emit", "unknown", self.src, status=2)
        self.src.write_bytes(example())
        self.cli("kakoi", "run", self.src, status=5, env={"KAKOI_RUNTIME": "missing"})
        self.cli("kakoi", "run", self.src, status=5, env={"KAKOI_LLVM_BIN": "missing"})

    def test_specification_attack_with_function_returns(self):
        self.src.write_bytes(attack())
        self.cli("kakoi", "check", self.src)
        # Miss, critical, normal, critical, normal. The expected HP values
        # come from the specification's set partitions and clamp policy.
        expected = b"1 100\n2 64\n3 47\n4 7\n5 1\n"
        env = {"KAKOI_TEST_RANKS": "0,13,12,15,1"}
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode, env=env), expected)


if __name__ == "__main__":
    unittest.main()
