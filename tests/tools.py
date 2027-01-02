"""Installed formatter and REPL contracts. Run outside the checkout."""
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess
import tempfile
import unittest

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"


class Tools(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="kakoi tools ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.file = self.root / "海 時計.koi"

    def cli(self, *args, data=b"", status=0, ranks="", stdout=subprocess.PIPE):
        result = subprocess.run(
            [shutil.which("kakoi"), *args], cwd=self.root, input=data,
            env={**os.environ, "PATH": "", "KAKOI_TEST_RANKS": ranks},
            stdout=stdout, stderr=subprocess.PIPE, timeout=10)
        self.assertEqual(result.returncode, status, (args, result.stdout, result.stderr))
        if status in (0, 6):
            self.assertEqual(result.stderr, b"")
        else:
            self.assertTrue(result.stderr)
        return result.stdout, result.stderr

    def test_lowered_plan_is_inspectable_without_llvm(self):
        self.file.write_bytes(b"fn main(){let x:float=1.5+2.0;print(x);}")
        compiler = shutil.which("kakoic")
        plans = []
        for level in ("-O0", "-O3"):
            result = subprocess.run([compiler, self.file, "--emit", "lowered", level],
                                    cwd=self.root, env={**os.environ, "PATH": ""},
                                    capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, b"")
            plan = self.file.with_suffix(".lowered")
            plans.append(plan.read_bytes())
            self.assertIn(b"NativeApply", plans[-1])
            plan.unlink()
        self.assertTrue(plans[1].startswith(plans[0]))
        self.assertIn(b"Verified native scalar rewrites", plans[1])

    def test_fmt_stream_check_and_comments(self):
        raw = ('// 海\r\nfn main(){let s:string="} // a  b\\n";/*before*/print(s); // finish\r\n'
               'if(true){print(-1+2*3);}else{print(0);}}').encode()
        out = self.cli("fmt", data=raw)[0]
        self.assertIn(b'    let s: string = "} // a  b\\n";', out)
        self.assertIn(b'/*before*/', out)
        self.assertIn(b'print(s);  // finish\n', out)
        self.assertIn(b'if (true) {\n        print(-1 + 2 * 3);\n    } else {', out)
        self.assertTrue(out.startswith("// 海\n".encode()))
        self.assertEqual(self.cli("fmt", "-", data=out)[0], out)
        self.assertEqual(self.cli("fmt", "--check", "-", data=raw, status=6)[0], b"")
        self.assertEqual(self.cli("fmt", "--check", data=out)[0], b"")

    def test_fmt_file(self):
        raw = b"fn main(){print(1);}"
        self.file.write_bytes(raw)
        self.file.chmod(0o640)
        self.assertEqual(self.cli("fmt", self.file, "--check", status=6)[0], b"")
        self.assertEqual(self.file.read_bytes(), raw)
        self.assertEqual(self.cli("fmt", self.file)[0], b"")
        self.assertEqual(self.file.read_bytes(), b"fn main() {\n    print(1);\n}\n")
        self.assertEqual(self.file.stat().st_mode & 0o777, 0o640)
        before = self.file.stat().st_ino
        self.cli("fmt", "--check", self.file)
        self.cli("fmt", self.file)
        self.assertEqual(before, self.file.stat().st_ino)
        self.assertEqual(list(self.root.iterdir()), [self.file])

    def test_declaration_check_mode_and_diagnostic_span(self):
        fragment = "/* 海 */ type T is int; fn f(x: T) -> T { return f(x); }".encode()
        self.file.write_bytes(fragment)
        self.cli("check", "--declarations", self.file)
        for command in (("check",), ("build",), ("run", "--interpret")):
            self.assertIn(b"InvalidEntry", self.cli(*command, self.file, status=1)[1])

        bad = "/* 海 */ type T is int; fn f(x: T) -> T { return f(x, true); }".encode()
        self.file.write_bytes(bad)
        expected = bad.index(b"f(x, true)")
        flag = "--diagnostic-format=json"
        for mode in ((), ("--declarations",)):
            raw = self.cli("check", *mode, self.file, flag, status=1)[1]
            found = [json.loads(line) for line in raw.splitlines()]
            self.assertTrue(any(d["code"] == "WrongArity" and
                                d["span"] == {"start": expected, "end": expected + 1}
                                for d in found), found)
        japanese = self.cli("check", "--declarations", self.file,
                            "--lang", "ja", status=1)[1].decode()
        self.assertIn("引数は 1 個必要", japanese)
        self.cli("check", "--declarations", "--declarations", self.file, status=2)
        self.cli("run", "--declarations", self.file, status=2)

    def test_return_diagnostic_order_and_byte_offsets(self):
        source = "/* 海 */ fn f()->int {} fn g()->int {return true;}".encode()
        self.file.write_bytes(source)
        expected = [("WrongType", 5, source.index(b"true"), 4),
                    ("MissingReturn", 7, source.index(b"}"), 1)]
        for mode in ((), ("--declarations",)):
            args = ("check", *mode, self.file)
            raw = self.cli(*args, "--diagnostic-format=json", status=1)[1]
            records = [json.loads(line) for line in raw.splitlines()]
            self.assertEqual([(r["code"], r["phase"], r["span"]) for r in records],
                             [(c, p, {"start": i, "end": i + n}) for c, p, i, n in expected])
            for lang, label in (("en", "bytes"), ("ja", "バイト")):
                text = self.cli(*args, "--lang", lang, status=1)[1].decode()
                positions = [text.index(f"{code} [{label} {i}..{i+n}]")
                             for code, _, i, n in expected]
                self.assertLess(*positions)

    def test_function_layout_and_modes(self):
        fragment = (b"/* head */fn neg(x:int)->int{return -x;} // tail\n"
                    b"fn twice(y:int)->int{return(neg(neg(y)));}")
        for flags, raw in [(["--declarations"], fragment),
                           ([], fragment + b"fn main(){print(twice(9));}")]:
            pretty = self.cli("fmt", *flags, data=raw)[0]
            self.assertIn(b"fn neg(x: int) -> int {\n    return -x;\n}  // tail", pretty)
            self.assertIn(b"/* head */", pretty)
            self.assertIn(b"return (neg(neg(y)));", pretty)
            self.assertEqual(self.cli("fmt", *flags, data=pretty)[0], pretty)
            self.cli("fmt", *flags, "--check", data=pretty)
            for source in (raw, pretty):
                self.file.write_bytes(source)
                self.cli("check", *flags, self.file)
                if not flags:
                    self.assertEqual(self.cli("run", self.file, "--interpret")[0], b"9\n")
        self.cli("fmt", "--declarations", "--declarations", status=2)

    def test_fmt_v03_aggregates_patterns_and_predicates(self):
        raw = (
            '/* 海 */type Status is enum{Pending,Confirmed};'
            'type Name is string[pattern:/[A-Z][a-z]+/];'
            'type R is struct{guest:Name;status:Status;start:int;end:int;}'
            'where{/* keep */value.start<value.end};'
            'fn main(){let raw:string="A //  B";'
            'let r:R={status:Status.Confirmed,guest:"Alice",start:1,end:2};'
            'print(raw,r.guest);}'
        ).encode()
        expected = (
            '/* 海 */ type Status is enum { Pending, Confirmed };\n'
            'type Name is string[pattern: /[A-Z][a-z]+/];\n'
            'type R is struct { guest: Name; status: Status; start: int; end: int; } '
            'where { /* keep */ value.start < value.end };\n\n'
            'fn main() {\n'
            '    let raw: string = "A //  B";\n'
            '    let r: R = { status: Status.Confirmed, guest: "Alice", start: 1, end: 2 };\n'
            '    print(raw, r.guest);\n'
            '}\n'
        ).encode()
        formatted = self.cli("fmt", data=raw)[0]
        self.assertEqual(formatted, expected)
        self.assertEqual(self.cli("fmt", data=formatted)[0], expected)
        self.cli("fmt", "--check", data=formatted)
        self.file.write_bytes(formatted)
        self.assertEqual(self.cli("run", self.file, "--interpret")[0], b"A //  B Alice\n")

    def test_function_fragment_diagnostics(self):
        prefix = "/* 海 */ ".encode()
        for code, src, token in [
                ("WrongArity", b"fn id(x:int)->int{return id();}", b"id()"),
                ("WrongType", b"fn bad()->int{return true;}", b"true"),
                ("MissingReturn", b"fn bad()->int{}", b"}")]:
            raw = prefix + src
            self.file.write_bytes(raw)
            i = raw.index(token)
            j = i + len(token.split(b"(")[0])
            for flags in ([], ["--declarations"]):
                records = []
                for lang, label in (("en", "bytes"), ("ja", "バイト")):
                    args = ["check", *flags, self.file, "--lang", lang]
                    text = self.cli(*args, status=1)[1].decode()
                    self.assertIn(f"{code} [{label} {i}..{j}]", text)
                    records.append(self.cli(*args, "--diagnostic-format=json", status=1)[1])
                self.assertEqual(records[0], records[1])
                error = json.loads(records[0])
                self.assertEqual((error["code"], error["span"]), (code, {"start": i, "end": j}))
            self.assertEqual(self.cli("fmt", "--declarations", self.file,
                                      "--diagnostic-format=json", status=1)[1], records[0])
            self.assertEqual(self.file.read_bytes(), raw)
            out, err = self.cli("repl", data=b"let n:int=3\n" + raw + b"\nn\n", status=1)
            self.assertEqual(out, b"3\n")
            self.assertIn(f"{code} [bytes {i}..{j}]".encode(), err)

    def test_session_keeps_declared_and_contextual_array_types(self):
        script = (
            b"type Hour is int[0..23]=>wrap;\n"
            b"let xs:array<Hour>=[Hour(24)];\n"
            b"let mut grid:array<array<Hour>>=[[], xs];\n"
            b"print(xs[0],grid[1][0]);\n"
            b"fn first(row:array<Hour>)->Hour{return row[0];}\n"
            b"first(xs)\n"
        )
        self.assertEqual(self.cli("repl", data=script), (b"0 0\n0\n", b""))

    def test_session_implicit_return_without_bindings(self):
        script = b"fn twice(n:int)->int{return n+n;}\ntwice(21)\n"
        self.assertEqual(self.cli("repl", data=script), (b"42\n", b""))

    def test_session_functions(self):
        script = b"""let mut n:int=9
type Hour is int[0..23]=>wrap; fn next(x:Hour)->Hour{
    return x+1;
}
let h:Hour=next(23)
fn show(y:int){print(y);}
show(n)
fn odd(x:int)->bool{if(x==0){return false;}return even(x-1);} fn even(x:int)->bool{return !odd(x);}
odd(3)
if(even(4)){n=7;}
n
next(h)
fn flip()->bool{return ?bool;}
let first:bool=flip()
first
flip()
first
"""
        out, _ = self.cli("repl", data=script, ranks="1,0")
        self.assertEqual(out, b"9\ntrue\n7\n1\ntrue\nfalse\ntrue\n")

    def test_session_function_rejection_and_rollback(self):
        script = b"""let saved:int=5
fn read()->int{return saved;}
fn id(x:int)->int{return x;}
fn id(x:int)->int{return x+1;}
fn main(){}
id(2)
let mut x:int=3
x=8; if(true){return;}
x
fn fail()->int{return 1/?int[0..1];} x=4; fail()
x
fail()
:reset
id(4)
"""
        out, err = self.cli("repl", data=script, ranks="0", status=1)
        self.assertEqual(out, b"2\n3\n3\n")
        for msg in (b"unknown value 'saved'", b"earlier entry", b"implicit main",
                    b"UnsupportedCore", b"ZeroDivisor", b"unknown callee 'fail'",
                    b"unknown callee 'id'"):
            self.assertIn(msg, err)

    def test_fmt_examples(self):
        for file in sorted(EXAMPLES.rglob("*.koi")):
            if file.parent.name == "rejected":
                continue
            with self.subTest(file=file.name):
                raw = file.read_bytes()
                formatted = self.cli("fmt", "-", data=raw)[0]
                self.assertEqual(self.cli("fmt", data=formatted)[0], formatted)
                self.file.write_bytes(formatted)
                self.cli("check", self.file)
                def run(path):
                    return self.cli("run", path, "--interpret", "--seed", "2026")
                self.assertEqual(run(file), run(self.file))

    def test_fmt_rejection_does_not_write(self):
        for raw, status, code in [
                (b"fn main(){\xff}", 1, b"InvalidEncoding"),
                (b"fn main(){let x:int=1}", 1, b"SyntaxError"),
                (b"fn main(){let x:int[2]=3;}", 1, b"ConstraintViolation"),
                (b"type T is int[1..3]{overflow=>random;};fn main(){}", 3, b"UnsupportedCore"),
                (b"type T is int @expires(10s) @writes(2);fn main(){}", 3, b"UnsupportedExtension"),
                (b"fn main(){print(" + b"!" * 100 + b"true);}", 4, b"ResourceLimit")]:
            with self.subTest(code=code):
                self.file.write_bytes(raw)
                for flags in [(), ("--check",)]:
                    out, err = self.cli("fmt", *flags, self.file, status=status)
                    self.assertIn(code, err)
                    self.assertEqual(out, b"")
                    self.assertEqual(self.file.read_bytes(), raw)

    def test_fmt_operator_and_comment_boundaries(self):
        raw = (b'/* top */fn main(){let mut x:int= -2;x-= -1; // note\n'
               b'/* { } */print((x - -3)*2,8/ /* div */ 2,"a  b\\n");}')
        formatted = self.cli("fmt", data=raw)[0]
        self.assertIn(b'x -= -1;  // note\n    /* { } */', formatted)
        self.assertIn(b'(x - -3) * 2, 8 / /* div */ 2', formatted)
        self.assertEqual(self.cli("fmt", data=formatted)[0], formatted)
        self.file.write_bytes(formatted)
        self.assertEqual(self.cli("run", self.file, "--interpret")[0], b"4 4 a  b\n\n")
        flag = "--diagnostic-format=json"
        for args in [(flag, "fmt"), ("fmt", "--check", flag)]:
            out, err = self.cli(*args, data=b"fn main(){let a:int=;}", status=1)
            self.assertEqual(out, b"")
            self.assertEqual(json.loads(err)["code"], "SyntaxError")
        self.cli(flag, "fmt", flag, status=2)

    def test_io(self):
        raw = b"fn main(){}"
        self.file.write_bytes(raw)
        link = self.root / "link.koi"
        link.symlink_to(self.file)
        self.cli("fmt", link, status=5)
        self.assertTrue(link.is_symlink())
        link.unlink()
        os.link(self.file, link)
        self.cli("fmt", self.file, status=5)
        link.unlink()
        self.file.chmod(0o444)
        self.cli("fmt", self.file, status=5)
        self.cli("fmt", "--check", self.file, status=6)
        self.assertEqual(self.file.read_bytes(), raw)
        with open("/dev/full", "wb") as sink:
            self.cli("fmt", data=raw, stdout=sink, status=5)
            self.cli("repl", data=b"123\n", stdout=sink, status=5)

    def test_fmt_staged_write_failure(self):
        # Make writing the temporary file fail even when CI runs as root.
        def limited():
            signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
            resource.setrlimit(resource.RLIMIT_FSIZE, (8, 8))

        raw = b"fn main(){print(123);}"
        self.file.write_bytes(raw)
        before = self.file.stat()
        result = subprocess.run(["kakoi", "fmt", self.file], cwd=self.root,
                                preexec_fn=limited, capture_output=True, timeout=10)
        self.assertEqual((result.returncode, result.stdout), (5, b""))
        self.assertTrue(result.stderr)
        self.assertEqual(self.file.stat().st_ino, before.st_ino)
        self.assertEqual(self.file.read_bytes(), raw)
        self.assertEqual(list(self.root.iterdir()), [self.file])

    def test_repl_values_effects_and_scope(self):
        script = b"""type Die is int[1..6];
let mut n:Die=1;
let d:Die=?Die;
print(d);
for(i in int[0..1]){
    n+=1;
    if(i==0){let n:int=42;print(n);}
}
n
d
?Die
"""
        self.assertEqual(self.cli("repl", data=script, ranks="4,1")[0], b"5\n42\n3\n5\n2\n")

    def test_repl_predicate_declarations_keep_later_constraint_diagnostics(self):
        data = (b"type Bad is int where value>0;\n"
                b"let n:int[0..1]=2;\nprint(7);\n")
        out, err = self.cli("repl", data=data, status=1)
        self.assertEqual(out, b"7\n")
        self.assertIn(b"ConstraintViolation", err)
        self.assertNotIn(b"UnsupportedCore", err)

    def test_repl_recovers_after_rejected_reservation(self):
        script = (
            "type RoomId is int;\n"
            "type UserId is int;\n"
            "type GuestName is string[len:1..40,pattern:/[A-Za-z][A-Za-z ]*/];\n"
            "type Minute is int[0..1440];\n"
            "type Status is enum{Pending,Confirmed};\n"
            "type Reservation is struct{room:RoomId;user:UserId;guest:GuestName;"
            "start:Minute;end:Minute;status:Status;} where {value.start<value.end};\n"
            "let wrong:Reservation={room:UserId(7),user:RoomId(101),guest:\"Saku\","
            "start:540,end:600,status:Status.Pending};\n"
            "let confirmed:Reservation={room:RoomId(101),user:UserId(7),guest:\"Saku\","
            "start:540,end:600,status:Status.Confirmed};\n"
            "confirmed.room\n"
            "confirmed.status\n"
        ).encode()
        out, err = self.cli("repl", data=script, status=1)
        self.assertEqual(out, b"101\nConfirmed\n")
        self.assertEqual(err.count(b"WrongType"), 2)
        self.assertNotIn(b"unknown value 'confirmed'", err)

    def test_repl_retains_declared_integer_width(self):
        out, err = self.cli("repl", data=b"let mut x:u8=u8(255)\nx=256;\nx\n", status=1)
        self.assertEqual(out, b"255\n")
        self.assertIn(b"ConstraintViolation", err)

    def test_repl_rollback(self):
        script = b"""type T is int[0..3];
let mut n:T=T(2);
n=8;
n
let n:int=7;
n
n=1; let bad:int=missing;
n
let x:bool=?bool; n=1; print(1 / ?int[0..1]);
n
x
?bool
"""
        out, err = self.cli("repl", data=script, ranks="1,0,0", status=1)
        self.assertEqual(out, b"2\n2\n2\n2\nfalse\n")
        for code in [b"ConstraintViolation", b"DuplicateBinding", b"UnknownName", b"ZeroDivisor"]:
            self.assertIn(code, err)
        self.assertIn(b"unknown value 'x'", err)

    def test_repl_multiline_and_eof(self):
        out, err = self.cli("repl", status=1, data=(
            b"/* { \n } */\nlet x:int=(1+\n2);\nprint(\"}\",x); // {\n"
            b"if(true){let y:int=; \nx\nif(false){\n"))
        self.assertEqual(out, b"} 3\n3\n")
        self.assertIn(b"SyntaxError", err)
        self.assertIn(b"incomplete", err)
        self.assertEqual(self.cli("repl", data=b"1 +\n2")[0], b"3\n")

    def test_repl_commands_only_at_boundaries(self):
        data = b"let n:int=12\n/*\n:reset\n:quit\n*/\nn\n:quit\n42\n"
        self.assertEqual(self.cli("repl", data=data)[0], b"12\n")

    def test_repl_atomicity_and_stream(self):
        data = (b"let x:int=1\nprint(999);let y:bool=?bool;let z:int=missing;\n"
                b"type Bad is bool; let a:Bad=1;\nlet b:Bad=true;\n"
                b"let mut n:int=1;\nn=4;print(5);print(1/?int[0..1]);\nn\n?bool\nx\n")
        out, err = self.cli("repl", data=data, ranks="0,1", status=1)
        self.assertEqual(out, b"5\n1\ntrue\n1\n")
        self.assertIn(b"UnknownType", err)
        self.assertIn(b"Kakoi runtime error: ZeroDivisor", err)

    def test_repl_nominal_policy_and_loop_state(self):
        data = (b"let x:int=10;\ntype Hour is int[0..23]=>wrap;\nlet mut h:Hour=Hour(22);\n"
                b"for(i in int[1..3]){h+=1;}\nh\n"
                b"let mut i:int[1..2]=1;\ni+=1;\ni+=1;\ni\n"
                b"let x:int=11;\nx\n")
        out, err = self.cli("repl", data=data, status=1)
        self.assertEqual(out, b"1\n2\n10\n")
        self.assertIn(b"ConstraintViolation", err)
        self.assertIn(b"first binding in an earlier entry", err)

    def test_repl_checks_independent_errors_before_feature_gaps(self):
        entry = b"if (true) { let x:int = missing; return; }"
        self.file.write_bytes(b"fn main() { " + entry + b" }")
        self.assertIn(b"UnknownName", self.cli("check", self.file, status=1)[1])
        out, err = self.cli("repl", data=entry + b"\n42\n", status=1)
        self.assertEqual(out, b"42\n")
        self.assertIn(b"<repl>:1:25: UnknownName", err)
        self.assertNotIn(b"UnsupportedCore", err)

        # A deferred feature gap must still prevent all effects.
        script = b"let mut n:int=7;\nn=8; print(n); if (true) { return; }\nn\n"
        out, err = self.cli("repl", data=script, status=1)
        self.assertEqual(out, b"7\n")
        self.assertIn(b"UnsupportedCore", err)

    def test_repl_distinguishes_implicit_main_from_history(self):
        out, err = self.cli("repl", data=b"type main is int;\n42\n", status=1)
        self.assertEqual(out, b"42\n")
        self.assertIn(b"<repl>:1:6: DuplicateBinding", err)
        self.assertNotIn(b"earlier entry", err)
        self.assertIn(b"implicit", err)

    def test_repl_reset(self):
        out, err = self.cli("repl", status=1, data=(
            b"type F is int[0..2];\nlet x:F=F(1);\n:reset\nx\nlet t:F=1;\nlet x:int=7;\nx\n:quit\n8\n"))
        self.assertEqual(out, b"7\n")
        self.assertIn(b"UnknownName", err)
        self.assertIn(b"UnknownType", err)

    def test_repl_no_text_roundtrip(self):
        script = ('let s:string="a\\n海\\u{0}";\nlet c:char=\'海\';\n'
                  'let mut n:int[1..5]=1;\nif(?bool){n=5;}else{n=2;}\n'
                  'print(n,c,s);\nn=7;\nn\n').encode()
        out, err = self.cli("repl", data=script, status=1, ranks="0")
        self.assertEqual(out, "2 海 a\n海\0\n2\n".encode())
        self.assertIn(b"ConstraintViolation", err)

    def test_bad_options(self):
        for args in [("fmt", "a", "b"), ("fmt", "--check", "--check"),
                     ("fmt", "--unknown"), ("repl", "x"), ("repl", "--lang", "ja")]:
            self.cli(*args, status=2)


if __name__ == "__main__":
    unittest.main()
