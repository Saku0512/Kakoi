"""Installed-tool checks for native selection, failure isolation and doctor."""
import json
import os
from pathlib import Path
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "proofs"))
from source_input import attack


LEVELS = ("-O0", "-O1", "-O2", "-O3")
CLOCK = (Path(__file__).resolve().parents[1] / "examples/clock.koi").read_bytes()


def generated_rows(seed, count):
    # The expected quotient uses only nonnegative floor division. Derive the
    # signed remainder from a = q*b + r independently of both Kakoi backends.
    rng = random.Random(seed)
    for i in range(count):
        a = rng.getrandbits(rng.choice((64, 127, 257, 521))) * (-1 if i % 2 else 1)
        b = (rng.getrandbits(131) or 1) * (-1 if (i // 2) % 2 else 1)
        lo = rng.randint(-1000, 1000)
        hi = lo + (0 if i % 13 == 0 else rng.randint(1, 1024))
        q = abs(a) // abs(b) * (-1 if (a < 0) != (b < 0) else 1)
        wrapped = lo + (a - lo) % (hi - lo + 1)
        yield (f"type N{i} is int[{lo}..{hi}]=>wrap;",
               f"print({a}+({b}),{a}-({b}),{a}*{b},{a}/{b},{a}%{b},N{i}({a}));",
               f"{a+b} {a-b} {a*b} {q} {a-b*q} {wrapped}\n".encode())


class Native(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="kakoi native ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.src = self.root / "時計.koi"
        self.src.write_bytes(CLOCK)
        self.out = self.root / "compiled file"
        self.tools = self.root / "tool bin"
        self.tools.mkdir()
        self.env = {**os.environ, "TMPDIR": str(self.root)}
        self.driver = Path(shutil.which("kakoi"))
        self.runtime = self.driver.parent.parent / "lib/kakoi/libkakoi_runtime.a"
        if not self.runtime.is_file():
            self.runtime = self.driver.parent / "libkakoi_runtime.a"

    def cli(self, *args, status=0, env=None):
        result = subprocess.run(args, cwd=self.root, capture_output=True,
                                env={**self.env, **(env or {})}, timeout=45)
        self.assertEqual(result.returncode, status, (args, result.stderr))
        self.assertEqual(result.stdout if status else result.stderr, b"")
        self.assertFalse(list(self.root.glob(".kakoi-*")))
        return result.stderr if status else result.stdout

    def llvm(self, tool):
        directory = os.getenv("KAKOI_LLVM_BIN")
        return (Path(directory) / tool if directory else Path(shutil.which(tool + "-19"))).absolute()

    def test_finite_domain_metadata_and_iteration_match_interpreter(self):
        self.src.write_text(r"""
            type Small is int[0..1];
            type Choice is int[0..3 step 2]|int[1..2];
            type Word is string[len:0..1,chars:char['a'..'b']];
            type Row is array<Small>[len:0..1];
            type Pair is struct{x:Small;y:bool;};
            type Zero is float[-0.0..0.0];
            type ZeroPair is array<Zero>[len:2];
            type Difference is Choice\int[1];
            fn main(){
                print(Choice::size,Word::size,Row::size,Pair::size,Zero::size,
                      ZeroPair::size,Difference::size,Zero::min);
                for(c in Choice){print(c);}
                for(w in Word){print(w);}
                for(row in Row){print(row);}
                for(pair in Pair){print(pair.x,pair.y);}
                for(z in Zero){print(z);}
                for(p in ZeroPair){print(1.0/p[0]>0.0,1.0/p[1]>0.0);}
                for(d in Difference){print(d);}
            }
        """, encoding="utf-8")
        expected = (b"3 3 3 4 1 1 2 0.0\n0\n1\n2\n\na\nb\n"
                    b"[]\n[0]\n[1]\n0 false\n0 true\n1 false\n1 true\n"
                    b"0.0\ntrue true\n0\n2\n")
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)

    def test_refined_empty_set_and_array_match_interpreter(self):
        self.src.write_text(r"""
            type Text is string|string;
            type EmptyText is Text[len:0];
            type Rows is array<int>|array<int>;
            type EmptyRows is Rows[len:0];
            type Big is int[0..10000000];
            type EmptyBig is array<Big>[len:0];
            type Positive is int where 1/value>0;
            type One is Positive[1];
            type OneSet is One|One;
            type RefinedOne is OneSet[0..1];
            type Even is int[0.. step 2];
            type Odd is int[1.. step 2];
            type FarOdd is int[1000000000001.. step 2];
            type NoEven is Even\Even;
            type NoParity is Even&Odd;
            type NoGap is Even&FarOdd;
            type Prefix is Even&int[..5];
            type First is Even\int[2..];
            fn main(){
                print(EmptyText::size,EmptyRows::size,EmptyBig::size,RefinedOne::size,
                      NoEven::size,NoParity::size,NoGap::size,Prefix::size,First::size);
                for(s in EmptyText){print(s);}
                for(a in EmptyRows){print(a);}
                for(a in EmptyBig){print(a);}
                for(x in RefinedOne){print(x);}
                for(x in NoEven){print(x);}
                for(x in NoParity){print(x);}
                for(x in NoGap){print(x);}
                for(x in Prefix){print(x);}
                for(x in First){print(x);}
            }
        """, encoding="utf-8")
        expected = b"1 1 1 1 0 0 0 3 1\n\n[]\n[]\n1\n0\n2\n4\n0\n"
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)

    def wrapper(self, tool, body):
        path = self.tools / tool
        path.write_text("#!/bin/sh\nset -eu\n" + body + "\n", encoding="utf-8")
        path.chmod(0o755)
        return path

    def test_rational_output_and_failed_print(self):
        self.src.write_text("""
            type Half is rational[1/2];
            fn quotient(x:int, y:int)->rational{return rational(x)/rational(y);}
            fn main(){
                let third:rational=quotient(2,-6);
                let big:rational=rational(18446744073709551617);
                print(quotient(2,4) in Half,third,big*big/big,third+third+third,1/2);
            }""")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 b"true -1/3 18446744073709551617 -1 0\n")
        self.src.write_text("""
            fn main(){
                let d:int=?int[0..1];
                print("before");
                print("partial", rational(1)/rational(d));
            }""")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                result = subprocess.run(["kakoi", "run", self.src, mode], capture_output=True,
                                        cwd=self.root, env={**self.env, "KAKOI_TEST_RANKS": "0"})
                self.assertEqual((result.returncode, result.stdout, result.stderr),
                                 (1, b"before\n", b"Kakoi runtime error: ZeroDivisor\n"))

    def test_doctor_installed_and_overrides(self):
        prefix = self.root / "local prefix"
        driver = prefix / "bin/kakoi"
        runtime = prefix / "lib/kakoi/libkakoi_runtime.a"
        for old, new in [(self.driver, driver), (self.runtime, runtime)]:
            new.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(old, new)
        before = set(self.root.rglob("*"))
        report = self.cli(driver, "doctor")
        self.assertEqual(before, set(self.root.rglob("*")))
        self.assertIn(self.cli(driver, "--version").strip(), report)
        self.assertIn(b"x86_64-unknown-linux-gnu", report)
        self.assertIn(os.fsencode(runtime), report)
        self.assertIn(b"Native link check passed", report)
        for tool in ("opt", "llc"):
            (self.tools / tool).symlink_to(self.llvm(tool))
        cc = self.tools / "link driver"
        cc.symlink_to(shutil.which("cc"))
        archive = self.tools / "custom archive.a"
        runtime.rename(archive)
        config = {"KAKOI_LLVM_BIN": self.tools.name, "CC": str(cc.relative_to(self.root)),
                  "KAKOI_RUNTIME": str(archive.relative_to(self.root))}
        report = self.cli(driver, "doctor", env=config)
        for path in [cc, archive, self.tools / "opt", self.tools / "llc"]:
            self.assertIn(os.fsencode(path), report)
        self.assertEqual(report.count(b"(LLVM 19.1.7)"), 2)
        self.assertEqual(self.cli(driver, "run", self.src, env=config), b"Saku 0\n")

    def test_doctor_requires_block_membership_and_correction_symbols(self):
        # A scalar-only runtime used to pass the link check. Remove one
        # definition at a time, leaving the installed archive untouched.
        archive = self.root / "incomplete.a"
        for name in ("condition", "stage", "enter", "between", "scalar_count",
                     "wrap", "clamp", "bounce", "char", "char_scalar", "scalar_rank", "byte_count",
                     "starts_with", "ends_with", "draw", "seed", "to_rational",
                     "call_enter", "call_leave", "depth_enter", "depth_leave",
                     "trap", "zero_divisor", "float", "float_bits",
                     "bool", "i64", "u64", "int_i64", "int_u64", "enum",
                     "array_set_take", "record_update_take"):
            symbol = "koi_v1_" + name
            with self.subTest(symbol=symbol):
                subprocess.run(["objcopy", "--redefine-sym", symbol + "=missing_" + symbol,
                                self.runtime, archive], check=True)
                error = self.cli("kakoi", "doctor", status=5,
                                 env={"KAKOI_RUNTIME": str(archive)})
                self.assertIn(b"Native link check failed", error)
                self.assertIn(symbol.encode(), error)

    def test_doctor_and_backend_reject_bad_tools(self):
        bad = self.root / "invalid.a"
        bad.write_bytes(b"not a real archive")
        config = {"KAKOI_LLVM_BIN": str(self.tools), "CC": "no-such-link-driver",
                  "KAKOI_RUNTIME": "missing.a"}
        error = self.cli("kakoi", "doctor", status=5, env=config)
        for token in (b"KAKOI_LLVM_BIN", b"CC", b"KAKOI_RUNTIME", b"opt:", b"llc:"):
            self.assertIn(token, error)
        for key, value, hint in [
            ("CC", "no-such-link-driver", b"CC"), ("CC", "false", b"CC"),
            ("CC", "true", b"CC"), ("KAKOI_RUNTIME", "missing", b"KAKOI_RUNTIME"),
            ("KAKOI_RUNTIME", str(bad), b"KAKOI_RUNTIME")
        ]:
            with self.subTest(key=key, value=value):
                self.assertIn(hint, self.cli("kakoi", "doctor", status=5, env={key: value}))
                self.cli("kakoi", "build", self.src, "-o", self.out, status=5, env={key: value})
                self.assertFalse(self.out.exists())
        # Correct archive signature, but none of the required symbols.
        bad.write_bytes(b"!<arch>\n")
        self.assertIn(b"link check failed", self.cli("kakoi", "doctor", status=5,
                                                      env={"KAKOI_RUNTIME": str(bad)}))

    def test_invalid_link_outputs_cannot_replace_executable(self):
        # Use real links for the cases where a plausible ELF header would
        # otherwise hide an unusable program. Never execute a rejected file.
        for name, body, reason in [
            ("empty", 'while [ "$1" != -o ]; do shift; done\n: > "$2"', b"empty output"),
            ("shared", 'exec cc -shared "$@"', b"ELF"),
            ("unmapped", 'exec cc -Wl,-e,0x7fffffff "$@"', b"ELF"),
            ("truncated", """cc "$@"
while [ "$1" != -o ]; do shift; done
truncate -s 64 "$2" """, b"ELF"),
            ("permissions", """cc "$@"
while [ "$1" != -o ]; do shift; done
chmod 0655 "$2" """, b"not executable by its owner"),
        ]:
            config = {"CC": str(self.wrapper(name, body))}
            for args in [("kakoi", "doctor"), ("kakoi", "build", self.src, "-o", self.out)]:
                with self.subTest(driver=name, command=args[1]):
                    self.out.write_bytes(b"previous")
                    error = self.cli(*args, status=5, env=config)
                    self.assertIn(reason, error)
                    self.assertEqual(self.out.read_bytes(), b"previous")

    def test_pie_and_non_pie_links(self):
        # Both ordinary executable formats remain supported.
        for flag in ("-pie", "-no-pie"):
            driver = self.wrapper("driver", f'exec cc {flag} "$@"')
            self.cli("kakoi", "build", self.src, "-o", self.out, env={"CC": str(driver)})
            self.assertEqual(self.cli(self.out), b"Saku 0\n")

    def test_incomplete_llc_output_is_not_published(self):
        (self.tools / "opt").symlink_to(self.llvm("opt"))
        self.wrapper("llc", """case "$1" in
  --version) exec "$LLC" "$@" ;;
  *) "$LLC" "$@"
     while [ "$1" != -o ]; do shift; done
     truncate -s 64 "$2" ;;
esac""")
        env = {"KAKOI_LLVM_BIN": str(self.tools), "LLC": str(self.llvm("llc"))}
        for kind, reason in [("obj", b"ELF"), ("asm", b"main")]:
            with self.subTest(kind=kind):
                self.out.write_bytes(b"old")
                error = self.cli("kakoic", self.src, "--emit", kind,
                                 "-o", self.out, status=5, env=env)
                self.assertIn(reason, error)
                self.assertEqual(self.out.read_bytes(), b"old")

    def test_doctor_reports_all_components_without_scratch_space(self):
        env = {"TMPDIR": str(self.src), "CC": "no-such-driver", "KAKOI_RUNTIME": "missing"}
        error = self.cli("kakoi", "doctor", status=5, env=env)
        for token in (self.cli("kakoi", "--version").strip(), b"opt:", b"llc:",
                      b"CC", b"KAKOI_RUNTIME", b"TMPDIR"):
            self.assertIn(token, error)
        self.assertNotIn(b"Native link check passed", error)

    def test_doctor_preserves_one_line_per_component(self):
        env = {"CC": "missing\nsecond line"}
        error = self.cli("kakoi", "doctor", status=5, env=env)
        self.assertIn("missing�second line".encode(), error)
        self.assertEqual(len(error.splitlines()), 5)

    def test_empty_but_valid_llvm_module_is_rejected(self):
        self.wrapper("opt", """case "$1" in
  -passes=verify,*) echo 'target triple = "x86_64-unknown-linux-gnu"' > module.ll ;;
  *) exec "$OPT" "$@" ;;
esac""")
        (self.tools / "llc").symlink_to(self.llvm("llc"))
        env = {"KAKOI_LLVM_BIN": str(self.tools), "OPT": str(self.llvm("opt"))}
        for kind in ("llvm-ir", "asm", "obj"):
            with self.subTest(kind=kind):
                self.out.write_bytes(b"old")
                error = self.cli("kakoic", self.src, "-O3", "--emit", kind,
                                 "-o", self.out, status=5, env=env)
                self.assertIn(b"main", error)
                self.assertEqual(self.out.read_bytes(), b"old")

    def test_mismatched_llvm_version(self):
        for bad in ("opt", "llc"):
            with self.subTest(tool=bad):
                for tool in ("opt", "llc"):
                    path = self.tools / tool
                    path.unlink(missing_ok=True)
                    if tool == bad:
                        self.wrapper(tool, "echo 'Debian LLVM version 18.1.0 (requires 19.1.7 )'")
                    else:
                        path.symlink_to(self.llvm(tool))
                env = {"KAKOI_LLVM_BIN": str(self.tools)}
                for args in [("kakoi", "doctor"), ("kakoic", self.src, "--emit", "obj")]:
                    error = self.cli(*args, status=5, env=env)
                    self.assertIn(b"18.1.0", error)
                    self.assertIn(b"19.1.7", error)
                    self.assertIn(os.fsencode(self.tools / bad), error)
                self.assertFalse(self.src.with_suffix(".o").exists())

    def test_invalid_options(self):
        for args in [("kakoi", "check", self.src, "-O0"), ("kakoi", "doctor", self.src),
                     ("kakoi", "run", "-O0", self.src, "--interpret"),
                     ("kakoi", "run", "--interpret", "-O1", self.src),
                     ("kakoi", "build", self.src, "-O"), ("kakoic", self.src, "-O4"),
                     ("kakoic", "-O1", self.src, "-O1"), ("kakoi", "run", "-O3", "-O2", self.src)]:
            with self.subTest(args=args):
                self.assertIn(b"Usage:", self.cli(*args, status=2))
        self.assertFalse(self.src.with_suffix("").exists())

    def test_pipeline_and_dump_stages(self):
        log = self.root / "log"
        env = {"KAKOI_LLVM_BIN": str(self.tools), "LOG": str(log)}
        for tool in ("opt", "llc"):
            env[tool.upper()] = str(self.llvm(tool))
            self.wrapper(tool, f'echo "{tool} $*" >> "$LOG"\nexec "${tool.upper()}" "$@"')
        def emit(kind, *flags):
            self.cli("kakoic", *flags, self.src, "--emit", kind, "-o", self.out, env=env)
            return self.out.read_bytes()

        kir = emit("kir")
        self.assertEqual(kir, emit("kir", "-O3"))
        self.assertFalse(log.exists())
        self.assertEqual(emit("llvm-ir"), emit("llvm-ir", "-O0"))
        for level in LEVELS:
            with self.subTest(level=level):
                module = emit("llvm-ir", level)
                self.assertNotIn(b".kakoi-", module)
                self.assertIn(b"@main(", module)
                self.assertIn(b"main", emit("asm", level))
                log.write_text("")
                self.assertTrue(emit("obj", level).startswith(b"\x7fELF"))
                calls = log.read_text()
                self.assertIn(f"-passes=verify,default<{level[1:]}>,verify", calls)
                self.assertIn("-verify-each", calls)
                self.assertLess(calls.index("-passes=verify -disable-output"), calls.index("llc -filetype"))
                self.assertIn(f" {level} -o ", calls)

    def test_invalid_transformed_ir_cannot_replace_output(self):
        self.wrapper("opt", """case "$1" in
  -passes=verify,*) echo 'invalid LLVM IR' > module.ll ;;
  *) exec "$OPT" "$@" ;;
esac""")
        env = {"KAKOI_LLVM_BIN": str(self.tools), "OPT": str(self.llvm("opt"))}
        self.out.write_bytes(b"old")
        for kind in ("llvm-ir", "obj", "exe"):
            self.assertIn(b"invalid LLVM IR", self.cli("kakoic", self.src, "-O2", "--emit", kind,
                          "-o", self.out, status=5, env=env))
            self.assertEqual(self.out.read_bytes(), b"old")

    def test_checked_array_index_evaluation_order(self):
        prefix = (
            b"fn mark(i:int)->int{print(i);return i;}"
            b"fn rows()->array<array<int>>{return [[mark(4),mark(5)]];}"
        )
        for index, status, expected in [
            (0, 0, b"4\n5\n0\n1\n5\n"),
            (-1, 1, b"4\n5\n-1\n"),
            (1, 1, b"4\n5\n1\n"),
        ]:
            self.src.write_bytes(prefix + f"fn main(){{print(rows()[mark({index})][mark(1)]);}}".encode())
            for mode in ("--interpret", "-O0", "-O3"):
                with self.subTest(index=index, mode=mode):
                    p = subprocess.run(["kakoi", "run", self.src, mode], cwd=self.root,
                                       env=self.env, capture_output=True, timeout=45)
                    self.assertEqual(p.returncode, status, p.stderr)
                    self.assertEqual(p.stdout, expected)
                    self.assertEqual(p.stderr, b"Kakoi runtime error: IndexOutOfBounds\n" if status else b"")

    def test_anonymous_record_arrays_cross_return_and_parameter_boundaries(self):
        self.src.write_bytes(b"fn make()->array<struct{z:int;a:bool;}>{return [{a:true,z:9}];}"
                             b"fn take(xs:array<struct{a:bool;z:int;}>,i:int){print(xs[i].z,xs[i].a);}"
                             b"fn main(){take(make(),0);}")
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"9 true\n")

    def test_packed_aggregates_keep_copies_independent_at_every_level(self):
        self.src.write_text(r"""
            type Pair is struct{x:int;y:bool;};
            fn main(){
                let mut a:array<int>=[1,2,3];
                let b:array<int>=a;
                a[1]=7;
                print(a,b,a[0],a[1]);
                let mut c:array<int>=[0,1];
                c[0]=18446744073709551616;
                print(c);
                let mut p:Pair={x:1,y:true};
                let q:Pair=p;
                p.x=3;
                print(p,q);
            }
        """, encoding="utf-8")
        expected = (b"[1, 7, 3] [1, 2, 3] 1 7\n"
                    b"[18446744073709551616, 1]\n"
                    b"{3, true} {1, true}\n")
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)

    def test_scalar_rewrites_keep_choice_and_effect_order_at_every_level(self):
        self.src.write_bytes(b'fn main(){let x:bool=?bool;print(!x,!x,2+3);print(?bool);}')
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode,
                                          env={"KAKOI_TEST_RANKS": "0,1"}), b"true true 5\ntrue\n")

    def test_invariant_boolean_hoist_keeps_loop_and_draw_order(self):
        self.src.write_bytes(b"fn main(){let x:bool=?bool;for(i in int[1..3]){print(!x,i);}}")
        self.cli("kakoic", self.src, "-O1", "--emit", "lowered", "-o", self.out)
        self.assertIn(b"Hoist", self.out.read_bytes())
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode,
                                          env={"KAKOI_TEST_RANKS": "0"}), b"true 1\ntrue 2\ntrue 3\n")

    def test_order_and_failure_at_every_level(self):
        self.src.write_bytes(br'''type H is int[0..23]=>wrap;fn main(){let mut h:H=H(23);
            print("a\u{0}b",base(h+1),h+1);h+=1;print(h,-7/3,-7%3,18446744073709551616+1);
            h-=1;print(h);}''')
        expected = b"a\x00b 24 0\n0 -2 -1 18446744073709551617\n23\n"
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), expected)
                with open("/dev/full", "wb") as sink:
                    p = subprocess.run(["kakoi", "run", self.src, mode], cwd=self.root, env=self.env,
                                       stdout=sink, stderr=subprocess.PIPE, timeout=45)
                self.assertEqual(p.returncode, 5, p.stderr)
                self.assertIn(b"Kakoi output error", p.stderr)
                if mode != "--interpret":
                    self.cli("kakoi", "build", mode, self.src, "-o", self.out)
                    self.assertEqual(self.cli(self.out), expected)
        self.src.write_bytes(b"fn main(){print(1);print(1/0);}")
        rejection = self.cli("kakoi", "run", self.src, "--interpret", status=1)
        self.assertIn(b"ZeroDivisor", rejection)
        for level in LEVELS:
            self.assertEqual(self.cli("kakoi", "run", self.src, level, status=1), rejection)

    def test_draw_examples_and_default_source(self):
        self.env.pop("KAKOI_TEST_RANKS", None)
        for name, values in [("die", range(1, 7)), ("gapped", [-4, -3, -2, 2, 3, 4])]:
            source = Path(__file__).resolve().parents[1] / f"examples/{name}.koi"
            self.cli("kakoi", "build", source, "-o", self.out, env={"KAKOI_TEST_RANKS": ""})
            expected = [f"{n}\n".encode() for n in values]
            for args in [("kakoi", "run", source, "--interpret"), (self.out,)]:
                with self.subTest(example=name, engine=args[0]):
                    # Check support, never a statistical property of a sample.
                    self.assertIn(self.cli(*args), expected)
                    for rank, line in enumerate(expected):
                        self.assertEqual(self.cli(*args, env={"KAKOI_TEST_RANKS": str(rank)}), line)
        for mode in ["--interpret", "-O3"]:
            self.assertEqual(self.cli("kakoi", "run", self.src, mode,
                                      env={"KAKOI_TEST_RANKS": "bad"}), b"Saku 0\n")

    def test_seeded_draws_at_every_level(self):
        self.src.write_text("""type Gap is int[-4..-2 | 2..4];
            fn main(){
                let single:int=?int[9];
                let x:Gap=?Gap;
                let unused:bool=?bool;
                let gate:bool=?bool;
                if(false && ?bool){print(?int[1..6]);}
                if(true || ?bool){print(single,x,x,gate);}
                print(?int[0..340282366920938463463374607431768211456],?int[0..255]);
            }""")
        # Independent SplitMix64 vectors. Seed 0 starts af cd 1d 7b:
        # reject rank 7, take rank 5, then two true Booleans. The 129-bit
        # draw rejects three 17-byte candidates. The last byte checks alignment.
        zero = b"9 4 4 true\n80642024665750080763273630552902133054 166\n"
        maximum = b"9 -4 -4 true\n329893733400300526253580426433632687918 71\n"
        # Truncation to a signed 32-bit seed would also preserve 0 and u64::MAX.
        high = b"9 -4 -4 false\n287152174395481080675168215102433290887 36\n"
        ranks = {"KAKOI_TEST_RANKS": "invalid"}
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode, "--seed", "0",
                                          env=ranks), zero)
                self.assertEqual(self.cli("kakoi", "run", "--seed", "18446744073709551615",
                                          self.src, mode, env=ranks), maximum)
                self.assertEqual(self.cli("kakoi", "run", self.src, mode, "--seed", "4294967296"),
                                 high)
                self.assertEqual(self.cli("kakoi", "run", "--seed", "000", mode, self.src), zero)

    def test_seeded_failure_and_next_run(self):
        self.src.write_text('fn main(){print(?int[0..255]);print("partial",6/?int[0..1],?bool);}')
        ranks = {"KAKOI_TEST_RANKS": "7,1,0"}
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                args = ["kakoi", "run", self.src, mode]
                # Seed 1 starts c1 5c. Only the first print completes.
                p = subprocess.run([*args, "--seed", "1"], cwd=self.root, capture_output=True,
                                   env={**self.env, **ranks}, timeout=45)
                self.assertEqual((p.returncode, p.stdout, p.stderr),
                                 (1, b"193\n", b"Kakoi runtime error: ZeroDivisor\n"))
                self.assertEqual(self.cli(*args, env=ranks), b"7\npartial 6 false\n")

    def test_seed_without_draws(self):
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, "--seed", "1", mode),
                                 b"Saku 0\n")

    def test_choice_trace_records_and_replays_across_engines(self):
        self.src.write_text("""type D is int[1..2]=>random;
            type P is array<bool>[len:2];
            type E is enum{A @weight(3),B @weight(1)};
            fn main(){if(false){print(?bool);}
                let p:P=?P;let d:D=9;print(p,d,2?E);}""")
        trace = self.root / "choices.trace"
        expected = b"[false, true] 2 [A, B]\n"
        for writer in ["--interpret", "-O0", "-O3"]:
            with self.subTest(writer=writer):
                self.assertEqual(self.cli("kakoi", "run", self.src, writer,
                                          env={"KAKOI_TEST_RANKS": "1,1,0,3",
                                               "KAKOI_TRACE_OUT": str(trace)}), expected)
                lines = trace.read_text().splitlines()
                self.assertEqual(lines[0], "KAKOI-TRACE-2")
                self.assertRegex(lines[1], r"^program:[0-9a-f]{16}$")
                self.assertEqual(len(lines), 6)
                for reader in ["--interpret", *LEVELS]:
                    self.assertEqual(self.cli("kakoi", "run", self.src, reader,
                                              env={"KAKOI_TRACE_IN": str(trace),
                                                   "KAKOI_TEST_RANKS": "invalid"}), expected)
                trace.write_text("\n".join(lines + ["42:0"]) + "\n")
                for reader in ["--interpret", "-O3"]:
                    result = subprocess.run(
                        ["kakoi", "run", self.src, reader], cwd=self.root,
                        env={**self.env, "KAKOI_TRACE_IN": str(trace)}, capture_output=True)
                    self.assertEqual((result.returncode, result.stdout), (1, expected))
                    self.assertIn(b"InvalidRank", result.stderr)

    def test_specification_attack_trace_replays_and_rejects_bad_inputs(self):
        self.src.write_bytes(attack())
        trace = self.root / "attack.trace"
        expected = b"1 100\n2 64\n3 47\n4 7\n5 1\n"
        ranks = "0,13,12,15,1"
        self.assertEqual(self.cli("kakoi", "run", self.src, "--interpret",
                                  env={"KAKOI_TEST_RANKS": ranks,
                                       "KAKOI_TRACE_OUT": str(trace)}), expected)
        recorded = trace.read_text(encoding="ascii").splitlines()
        self.assertEqual(len(recorded), 7)
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode,
                                          env={"KAKOI_TRACE_IN": str(trace)}), expected)
        trace.write_text("\n".join(recorded[:-1]) + "\n", encoding="ascii")
        for mode in ("--interpret", *LEVELS):
            result = subprocess.run(["kakoi", "run", self.src, mode], cwd=self.root,
                capture_output=True, timeout=45,
                env={**self.env, "KAKOI_TRACE_IN": str(trace)})
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, b"1 100\n2 64\n3 47\n4 7\n")
            self.assertIn(b"ChoiceExhausted", result.stderr)
        trace.write_text("\n".join([*recorded[:-1], "999:0"]) + "\n", encoding="ascii")
        for mode in ("--interpret", *LEVELS):
            result = subprocess.run(["kakoi", "run", self.src, mode], cwd=self.root,
                capture_output=True, timeout=45,
                env={**self.env, "KAKOI_TRACE_IN": str(trace)})
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, b"1 100\n2 64\n3 47\n4 7\n")
            self.assertIn(b"InvalidRank", result.stderr)

    def test_odds_is_exact_and_does_not_consume_live_choices(self):
        self.src.write_text("""type Die is int[1..6];
            fn main(){let target:int=1;
                print(odds{?Die+?Die==7},odds{let x:Die=?Die;x+x==7},
                      odds{?bool&&?Die==target},?Die);}""")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode,
                                          env={"KAKOI_TEST_RANKS": "0"}),
                                 b"1/6 0 1/12 1\n")

    def test_choice_trace_rejects_other_nominal_program_and_can_be_copied(self):
        trace = self.root / "recorded.trace"
        copied = self.root / "copied.trace"
        self.src.write_text("type Choice is enum{A @weight(1),B @weight(1)};"
                            "fn main(){print(?Choice);}")
        self.assertEqual(self.cli("kakoi", "run", self.src, "--interpret",
                                  env={"KAKOI_TEST_RANKS": "0",
                                       "KAKOI_TRACE_OUT": str(trace)}), b"A\n")
        self.assertEqual(self.cli("kakoi", "run", self.src, "-O3",
                                  env={"KAKOI_TRACE_IN": str(trace),
                                       "KAKOI_TRACE_OUT": str(copied)}), b"A\n")
        self.assertEqual(copied.read_bytes(), trace.read_bytes())
        self.cli("kakoic", self.src, "--emit", "exe", "-o", self.out)
        self.assertEqual(self.cli(self.out, env={"KAKOI_TRACE_IN": str(trace)}), b"A\n")
        self.src.write_text("type Choice is enum{C @weight(1),D @weight(1)};"
                            "fn main(){print(?Choice);}")
        for mode in ["--interpret", "-O3"]:
            self.assertIn(b"InvalidRank", self.cli("kakoi", "run", self.src,
                mode, status=1, env={"KAKOI_TRACE_IN": str(trace)}))

    def test_choice_trace_rejects_bad_header_missing_and_mismatched_draws(self):
        self.src.write_text("fn main(){print(?bool);}")
        trace = self.root / "bad.trace"
        self.cli("kakoi", "run", self.src, "--interpret", env={
            "KAKOI_TEST_RANKS": "0", "KAKOI_TRACE_OUT": str(trace)})
        header, program, _ = trace.read_text().splitlines()
        self.assertEqual(header, "KAKOI-TRACE-2")
        prefix = f"{header}\n{program}\n"
        for contents, code in [("KAKOI-TRACE-1\n42:0\n", b"InvalidRank"),
                               (prefix, b"ChoiceExhausted"),
                               (prefix + "42:x\n", b"InvalidRank"),
                               (prefix + "42:2\n", b"InvalidRank"),
                               (prefix + "49:0\n", b"InvalidRank")]:
            trace.write_text(contents)
            for mode in ["--interpret", "-O3"]:
                with self.subTest(contents=contents, mode=mode):
                    self.assertIn(code, self.cli("kakoi", "run", self.src,
                                                 mode, status=1,
                                                 env={"KAKOI_TRACE_IN": str(trace)}))

    def test_record_field_corrections_follow_source_order(self):
        self.src.write_text("""type D is int[1..2]=>random;
            type R is struct{a:D;b:bool;};
            fn main(){
                let first:R={a:9,b:?bool};
                let second:R={b:?bool,a:9};
                let valid:R={a:1,b:?bool};
                print(first.a,first.b,second.a,second.b,valid.a,valid.b);
            }""")
        self.check_draw_runs([("0,1,0,1,0", b"1 true 2 false 1 false\n", None)])

    def test_typed_call_corrections_follow_source_order(self):
        self.src.write_text("""type D is int[1..2]=>random;
            fn f(a:D,b:bool)->int{print(a,b);return 3;}
            fn main(){print(f(9,?bool));}""")
        self.check_draw_runs([
            ("0,1", b"1 true\n3\n", None),
            ("0", b"", "ChoiceExhausted"),
            ("-1,1", b"", "InvalidRank"),
        ])

    def test_standalone_record_corrections_follow_source_order(self):
        self.src.write_text("""type D is int[1..2]=>random;
            fn main(){print({a:D(2)+1,b:?bool});}""")
        self.check_draw_runs([
            ("0,1", b"{1, true}\n", None),
            ("0", b"", "ChoiceExhausted"),
            ("-1,1", b"", "InvalidRank"),
        ])

    def test_nested_record_draws_cover_each_complete_value(self):
        self.src.write_text("""type Inner is struct{x:bool;};
            type Outer is struct{inner:Inner;y:bool;};
            fn main(){let v:Outer=?Outer;print(v.inner.x,v.y);}""")
        self.check_draw_runs([
            ("0", b"false false\n", None),
            ("1", b"false true\n", None),
            ("2", b"true false\n", None),
            ("3", b"true true\n", None),
        ])

    def test_battle_at_every_level(self):
        battle = Path(__file__).resolve().parents[1] / "examples/battle.koi"
        self.cli("kakoi", "check", battle)
        replay = (b"Turn 1 damage 4 HP 21\nTurn 2 damage 6 HP 15\nTurn 3 damage 5 HP 10\n"
                  b"Turn 4 damage 2 HP 8\nTurn 5 damage 1 HP 7\nSurvived\n")
        self.assertEqual(self.cli("kakoi", "run", battle, "--seed", "2026"), replay)
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", battle, "--seed", "2026", mode), replay)
        # Four maximum hits exhaust the stream. Turn 5 must skip its draw.
        self.check_draw_runs([
            ("7,7,7,7", b"Turn 1 damage 8 HP 17\nTurn 2 damage 8 HP 9\nTurn 3 damage 8 HP 1\n"
                        b"Turn 4 damage 8 HP 0\nTurn 5 KO\nDefeated\n", None),
            ("0,0,0,0,0", b"Turn 1 damage 1 HP 24\nTurn 2 damage 1 HP 23\nTurn 3 damage 1 HP 22\n"
                          b"Turn 4 damage 1 HP 21\nTurn 5 damage 1 HP 20\nSurvived\n", None),
            ("4,4,4,4,4", b"Turn 1 damage 5 HP 20\nTurn 2 damage 5 HP 15\nTurn 3 damage 5 HP 10\n"
                          b"Turn 4 damage 5 HP 5\nTurn 5 damage 5 HP 0\nDefeated\n", None),
        ], source=battle)

    def check_draw_runs(self, cases, source=None):
        # Compile once per level, then reuse each binary with different streams.
        source = source or self.src
        for mode in ["--interpret", *LEVELS]:
            if mode == "--interpret":
                args = ("kakoi", "run", source, mode)
            else:
                self.cli("kakoi", "build", mode, source, "-o", self.out,
                         env={"KAKOI_TEST_RANKS": "invalid"})
                args = (self.out,)
            for stream, output, error in cases:
                with self.subTest(mode=mode, stream=stream):
                    p = subprocess.run(args, cwd=self.root, capture_output=True, timeout=45,
                                       env={**self.env, "KAKOI_TEST_RANKS": stream})
                    expected = f"Kakoi runtime error: {error}\n".encode() if error else b""
                    self.assertEqual((p.returncode, p.stdout, p.stderr),
                                     (1 if error else 0, output, expected))

    def test_family_transitions_match_all_engines(self):
        self.src.write_text("""
            type Egg is int[0..9] { overflow => evolve(Chicken); };
            type Chicken is int[10..99] {
                underflow => evolve(Egg); overflow => evolve(Phoenix);
            };
            type Phoenix is int[100..999] {
                underflow => evolve(Chicken); overflow => clamp;
            };
            family Pet is Egg | Chicken | Phoenix;
            fn main(){
                let mut pet:Pet=Egg(0);
                pet+=15;print(typeof(pet));
                pet+=100;print(typeof(pet));
                pet-=110;print(typeof(pet),pet);
            }
        """, encoding="utf-8")
        for mode in ("--interpret", *LEVELS):
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 b"Chicken\nPhoenix\nEgg 5\n")

        self.src.write_text("""
            type A is int[0..9]{overflow=>evolve(B);};
            type B is int[10..19]{underflow=>evolve(A);overflow=>clamp;};
            family F is A|B;
            fn step(x:F,n:int[10|30])->F{return x+n;}
            fn main(){let x:F=A(0);let n:int[10|30]=?int[10|30];
                let y:F=step(x,n);print(typeof(y),y,typeof(x),x);}
        """, encoding="utf-8")
        self.check_draw_runs([("0", b"B 10 A 0\n", None),
                              ("1", b"B 19 A 0\n", None)])
        self.src.write_text("""
            type A is int[0..9]{overflow=>evolve(B);};
            type B is int[10..19]{overflow=>respawn(10);};
            family F is A|B;
            fn main(){let mut f:F=A(0);f+=?int[10|30];print(typeof(f),f);}
        """, encoding="utf-8")
        self.check_draw_runs([("0", b"B 10\n", None), ("1", b"B 10\n", None)])

        self.src.write_text("""
            type A is int[0]{overflow=>evolve(B);};
            type B is int[1]{underflow=>evolve(A);};
            family F is A|B where value>=0;
            fn main(){let mut x:F=A(0);x+=?int[0|1];print(typeof(x),x);}
        """, encoding="utf-8")
        self.check_draw_runs([("0", b"A 0\n", None), ("1", b"B 1\n", None)])

        self.src.write_text("""
            type A is int[0..4 step 2]{overflow=>wrap;underflow=>evolve(B);};
            type B is int[5]{underflow=>evolve(A);};
            family F is A|B;
            fn main(){let mut x:F=A(0);x+=?int[5];print(typeof(x),x);}
        """, encoding="utf-8")
        self.check_draw_runs([("0", b"A 0\n", None)])
        self.src.write_text(self.src.read_text(encoding="utf-8").replace("?int[5]", "?int[6]"),
                            encoding="utf-8")
        self.assertIn(b"MissingEvidence", self.cli("kakoi", "check", self.src, status=1))
        self.src.write_text("""
            type A is int[0..9]{overflow=>evolve(B);};
            type B is int[10..19]{overflow=>value/3;};
            family F is A|B;
            fn main(){let mut f:F=A(0);f+=?int[10|30];print(typeof(f),f);}
        """, encoding="utf-8")
        self.check_draw_runs([("0", b"B 10\n", None), ("1", b"B 10\n", None)])

    def test_draw_order_at_every_level(self):
        self.src.write_text("""type Face is int[1..6]=>wrap;
            type Gate is bool;
            fn main(){
                let singleton:int=?int[9];
                let unused:bool=?bool;
                let x:Face=?Face;
                print(x,x,x+1,base(x+1));
                let mut sum:int=0;
                for(i in int[1..4]){
                    let gate:Gate=?Gate;
                    if(gate && ?bool){sum+=?int[10..16];}
                    else if(gate || ?bool){sum+=?int[1..7];}
                    print(i,gate,sum);
                }
                print(?int[0..9]-?int[0..9], ?int[0..9]);
            }""")
        # For each gate only one of the two right operands is evaluated.
        stream = "0,1,5," "0,0," "0,1,4," "1,0,5," "1,1,3,"
        trace = b"6 6 1 7\n1 false 0\n2 false 5\n3 true 11\n4 true 24\n"
        self.check_draw_runs([
            (stream + "9,7,4,invalid", trace + b"2 4\n", None),
            (stream + "9,7", trace, "ChoiceExhausted"),
            ("1", b"", "InvalidRank"),
            ("0,2", b"", "InvalidRank"),
            ("0,1", b"", "ChoiceExhausted"),
        ])

    def test_nested_draws_against_reference(self):
        self.src.write_text("""type T is int[0..10]=>clamp;
            fn main(){
                let mut hp:T=?int[-5..15];let mut x:int=?int[-6..4];let mut y:int=?int[2..9];
                for(i in int[-2|1..2]){
                    for(j in int[3..4]){
                        let a:int=x;
                        if(?bool && (?bool || x<0)){x=y;y=a;hp+=?int[-4..6];}
                        else if(?bool){hp-=?int[1..5];y+=j;}
                        else{x+=i;let x:int=?int[1..2];print(x);}
                        print(hp,x,y,a);
                    }
                }
                print(?int[0..1]);
            }""")

        def reference(seed):
            # Record the choices requested by independent Python control flow.
            rng = random.Random(seed)
            ranks, lines = [], []

            def draw(lo, hi):
                value = rng.randint(lo, hi)
                ranks.append(str(value - lo))
                return value

            hp = min(10, max(0, draw(-5, 15)))
            x, y = draw(-6, 4), draw(2, 9)
            for i in [-2, 1, 2]:
                for j in [3, 4]:
                    a = x
                    if draw(0, 1) and (draw(0, 1) or x < 0):
                        x, y = y, a
                        hp = min(10, max(0, hp + draw(-4, 6)))
                    elif draw(0, 1):
                        hp = max(0, hp - draw(1, 5))
                        y += j
                    else:
                        x += i
                        lines.append(str(draw(1, 2)))
                    lines.append(f"{hp} {x} {y} {a}")
            lines.append(str(draw(0, 1)))
            return ",".join(ranks), ("\n".join(lines) + "\n").encode(), None

        self.check_draw_runs([reference(seed) for seed in range(100)])

    def test_huge_draw_ranks_at_every_level(self):
        bound = 1 << 160
        # Known negative prefix [-bound..-1], then a small union whose
        # distinct ascending members Python can enumerate independently.
        tail = sorted({0, 11, 15, *range(7, 10), *range(9, 11)})
        self.src.write_text(f"""type Gap is int[11|7..9|-{bound}..-1|9..10|-1..0|15|15];
            fn main(){{let n:Gap=?Gap;print(n, n in Gap);}}""")
        pairs = [(0, -bound), (1 << 128, (1 << 128) - bound), (bound - 1, -1)]
        pairs.extend(enumerate(tail, bound))
        cases = [(str(rank), f"{n} true\n".encode(), None) for rank, n in pairs]
        cases.append((str(bound + len(tail)), b"", "InvalidRank"))
        self.check_draw_runs(cases)

    def test_draw_failures_at_every_level(self):
        self.src.write_text('fn main(){print(42);print("partial",6/?int[0..2],7%?int[0..2],?bool);}')
        # A failure suppresses this print and wins over any later bad rank.
        cases = [
            ("", b"42\n", "ChoiceExhausted"),
            ("1,1", b"42\n", "ChoiceExhausted"),
            ("0,bad", b"42\n", "ZeroDivisor"),
            ("1,0,bad", b"42\n", "ZeroDivisor"),
            ("1,2,1,bad", b"42\npartial 6 1 true\n", None),
        ]
        for bad in ["-1", "+1", " 1", "1 ", "１", "1.0", "3", "1,", "1,,0", "1,1,2"]:
            cases.append((bad, b"42\n", "InvalidRank"))
        self.check_draw_runs(cases)

    def test_source_branches_and_boolean_chains_at_every_level(self):
        rows, expected = [], []
        for n in range(8):
            a, b, c = (bool(n & mask) for mask in (4, 2, 1))
            rows.append(f"""
                if (true) {{
                    let a:bool={str(a).lower()}; let b:bool={str(b).lower()}; let c:bool={str(c).lower()};
                    let mut result:int=0;
                    if(a){{if(b){{result=1;}}else{{result=2;}}}}
                    else if(b){{result=3;}}else if(c){{result=4;}}
                    let mixed:bool=a||b&&c;
                    print(result,a&&b,a||b,mixed,(a||b)&&c);
                }}
            """)
            result = (1 if b else 2) if a else (3 if b else 4 if c else 0)
            expected.append(f"{result} {a and b} {a or b} {a or b and c} {(a or b) and c}".lower())
        rows.append("""
            let mut d:int=0; let mut x:int=9;
            if(false && 1/d==0){print(99);}
            if(true || 1/d==0){let x:int=x+1;d=x;}else if(1/d==0){print(98);}
            print(x,d,20/d);
        """)
        expected.append("9 10 2")
        self.src.write_text("fn main(){" + "".join(rows) + "}", encoding="utf-8")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 ("\n".join(expected) + "\n").encode())

    def test_finite_integer_loops_at_every_level(self):
        # Compute the reference trace without using either Kakoi engine.
        big = 1 << 128
        trace = []
        x, y = 1, 2
        for i in sorted({-5, -4, -3, -2, -1, 1, big}):
            for j in [0, 1, 2]:
                if i < 0 and j != 1:
                    x, y = y, x
                else:
                    x += i + j
                trace.append(f"{i} {j} {x} {y} あ\n".encode())
        trace.append(f"{x} {y}\n".encode())
        total = Path(__file__).resolve().parents[1] / "examples/sum.koi"
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(example=total.name, mode=mode):
                self.assertEqual(self.cli("kakoi", "run", total, mode), b"8385\n")
        self.src.write_text(f"""fn main() {{
            let tag:string="あ"; let mut x:int=1; let mut y:int=2;
            for (i in int[2..1]) {{ print(0); x=0; }}
            for (i in int[{big}|-5..-3|-4..-1|1]) {{
                for (j in int[0..2]) {{
                    if (i<0 && j!=1) {{ let old:int=x; x=y; y=old; }}
                    else {{ x+=i+j; }}
                    print(i,j,x,y,tag);
                }}
            }}
            let finalX:int[{x}]=x; let finalY:int[{y}]=y;
            print(finalX, finalY);
        }}""", encoding="utf-8")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"".join(trace))

    def test_domains_and_membership_at_every_level(self):
        bound = 1 << 160
        rows = [rf"""
            type A is int[-7..6];
            type B is int[-2..2];
            type Gap is A \ B;
            type Empty is (A | B) \ A;
            type Huge is int[-{bound}..{bound} | {bound+2}];
            type Single is int[{bound}];
            type W is int[0..3]=>wrap;
            type Pair is string[len:2];
            fn main(){{
                let Gap:int=123;
                print(Gap,Gap::min,Gap::max,Gap::size,Empty::size);
                print(Huge::size,Huge::min,Huge::max,Single::min,Single::size);
                let mut x:int=4;
                print(x in W, W(x), x, W(3)+1 in W, W(3)+1);
                print("海🌙" in Pair, "é" in Pair, "é" in Pair, "a\u{{0}}" in Pair);
                if(x in Gap && x in int[4|7]){{x=0;}}
                print(x in Gap,x in Empty,x in int \ Gap,true in bool);
            """]
        expected = ["123 -7 6 9 0", f"{2*bound+2} {-bound} {bound+2} {bound} 1",
                    "false 0 4 false 0", "true true false true", "false false true true"]
        a = set(range(-7, 7))
        b = set(range(-2, 3))
        for n in range(-9, 10):
            rows.append(f"print({n} in Gap,{n} in B|int[7],{n} in A&B,{n} in B);")
            expected.append(f"{n in (a-b)} {n in (b|{7})} {n in (a&b)} {n in b}".lower())
        self.src.write_text("".join(rows)+"}", encoding="utf-8")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 ("\n".join(expected)+"\n").encode())

    def test_where_predicates_at_every_level(self):
        self.src.write_text("""
            type Period is struct{start:int;end:int;}
                where ordered(value.start,value.end);
            type Risk is int where risky(value);
            fn ordered(start:int,end:int)->bool{return start<end;}
            fn risky(value:int)->bool{return 6/value>0;}
            fn show(raw:struct{start:int;end:int;}){
                if(raw in Period){let period:Period=raw;print(period.start,period.end);}
                else{print("reject");}
            }
            fn main(){show({start:1,end:4});show({start:4,end:1});
                show({start:2,end:2});print(2 in Risk);print(0 in Risk);}
        """, encoding="utf-8")
        reference = None
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                failed = subprocess.run(
                    ["kakoi", "run", self.src, mode], cwd=self.root,
                    capture_output=True, env=self.env, timeout=45)
                self.assertEqual(failed.returncode, 1, failed.stderr)
                self.assertEqual(failed.stdout, b"1 4\nreject\nreject\ntrue\n")
                self.assertIn(b"ZeroDivisor", failed.stderr)
                if reference is None:
                    reference = failed.stderr
                else:
                    self.assertEqual(failed.stderr, reference)

    def test_reservation_example_at_every_level(self):
        examples = Path(__file__).resolve().parents[1] / "examples"
        accepted = examples / "reservation.koi"
        expected = (
            b"confirmed 101 7 Saku 540 600\n"
            b"accepted 101 7 Saku 540 600\n"
            b"rejected\n"
            b"rejected\n"
        )
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", accepted, mode), expected)

        rejected = {
            "reservation-reversed.koi": "ConstraintViolation",
            "reservation-empty.koi": "ConstraintViolation",
            "reservation-name.koi": "ConstraintViolation",
            "reservation-swapped-ids.koi": "WrongType",
        }
        for name, code in rejected.items():
            source = examples / "rejected" / name
            reference = None
            for mode in ["--interpret", *LEVELS]:
                with self.subTest(name=name, mode=mode):
                    raw = self.cli(
                        "kakoi", "run", source, mode, "--diagnostic-format=json", status=1,
                    )
                    records = [json.loads(line) for line in raw.splitlines()]
                    count = 2 if name == "reservation-swapped-ids.koi" else 1
                    self.assertEqual([record["code"] for record in records], [code] * count)
                    if reference is None:
                        reference = raw
                    else:
                        self.assertEqual(raw, reference)

    def test_v040_charge_and_booking_scenarios_at_every_level(self):
        examples = Path(__file__).resolve().parents[1] / "examples"
        accepted = {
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
        for name, expected in accepted.items():
            source = examples / name
            for mode in ["--interpret", *LEVELS]:
                with self.subTest(name=name, mode=mode):
                    self.assertEqual(self.cli("kakoi", "run", source, mode), expected)

        rejected = {
            "prorated-charge-zero-divisor.koi": "ZeroDivisor",
            "prorated-charge-overflow.koi": "ConstraintViolation",
            "prorated-charge-invalid-correction.koi": "InvalidCorrection",
            "booking-batch-duplicate.koi": "ConstraintViolation",
            "booking-batch-unsorted.koi": "ConstraintViolation",
            "booking-batch-index.koi": "ConstraintViolation",
            "booking-batch-invariant.koi": "ConstraintViolation",
        }
        for name, code in rejected.items():
            source = examples / "rejected" / name
            reference = None
            for mode in ["--interpret", *LEVELS]:
                with self.subTest(name=name, mode=mode):
                    raw = self.cli(
                        "kakoi", "run", source, mode, "--diagnostic-format=json", status=1,
                    )
                    self.assertEqual(json.loads(raw)["code"], code)
                    if reference is None:
                        reference = raw
                    else:
                        self.assertEqual(raw, reference)

    def test_characters_and_utf8_at_every_level(self):
        rows = [r"""
            type Edge is char['\u{d7ff}'..'\u{e000}'|'🌙'];
            type Letter is char['A'..'Z'|'あ'..'ん'];
            type File is string[suffix:".koi",len:5..9];
            type Label is File[prefix:"海",bytes:7..10];
            fn main(){
                let mut c:Letter='A';
                let mut s:Label="海.koi";
                if(c=='A' && s in Label){c='あ';s="海a.koi";}
                print(c,base(c)=='あ',s,s in Label[len:6],char('🌙')>'猫');
                print('\u{0}','\u{10ffff}','\'','\\','\t');
                print("a\u{0}b" in string[prefix:"a\u{0}",suffix:"\u{0}b",len:3,bytes:3]);
                print("" in string[prefix:"",suffix:"",bytes:0]);"""]
        expected = ["あ true 海a.koi true true", "\0 \U0010ffff ' \\ \t", "true", "true"]
        for n in [0, 64, 65, 90, 91, 0xd7fe, 0xd7ff, 0xe000, 0xe001,
                  ord("あ"), ord("ん"), ord("🌙"), 0x10ffff]:
            literal = f"'\\u{{{n:x}}}'"
            rows.append(f"print({literal},{literal} in Edge,{literal} in Letter);")
            edge = n in [0xd7ff, 0xe000, ord("🌙")]
            letter = "A" <= chr(n) <= "Z" or "あ" <= chr(n) <= "ん"
            expected.append(f"{chr(n)} {str(edge).lower()} {str(letter).lower()}")
        for s in ["海.koi", "海.KOI", "a.koi", "海🌙.koi", "海海.koi", "海é.koi",
                  "é", "é", "ハ", "🌙", "", "海.koi.koi"]:
            rows.append(f'print("{s}" in Label,"{s}" in string[len:1,bytes:3],'
                        f'"{s}" in string[prefix:"é"]);')
            size = len(s.encode())
            valid = (s.startswith("海") and s.endswith(".koi") and
                     5 <= len(s) <= 9 and 7 <= size <= 10)
            expected.append(f'{valid} {len(s)==1 and size==3} {s.startswith("é")}'.lower())
        self.src.write_text("".join(rows)+"}", encoding="utf-8")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 ("\n".join(expected)+"\n").encode())

    def test_integer_corrections_at_every_level(self):
        def reflect(x, lo, hi):
            # Independent oracle for small excursions. Reflect once per crossing.
            if lo == hi:
                return lo
            while not lo <= x <= hi:
                edge = lo if x < lo else hi
                x = edge + (edge - x)
            return x

        huge = 1 << 200
        types, rows, expected = [], [], []
        for i, (lo, hi) in enumerate([(0, 10), (-9, -4), (-1, 0), (7, 7),
                                      (-huge, huge)]):
            types.append(f"type C{i} is int[{lo}..{hi}]=>clamp;"
                         f"type B{i} is int[{lo}..{hi}]=>bounce;")
            # Adding whole round trips changes only the clamp result.
            period = 2 * (hi - lo)
            cases = [(x, 0) for x in range(-23, 24, 3)]
            cases.extend([(lo, 0), (hi, 0), (lo - 1, 0), (hi + 1, 0),
                          (lo, -huge), (hi, huge), (13, huge), (-3, -huge)])
            for x, trips in cases:
                n = x + trips * period
                rows.append(f"print(C{i}({n}),B{i}({n}));")
                expected.append(f"{min(hi, max(lo, n))} {reflect(x, lo, hi)}")
        rows.append("let mut c:C0=9;let mut b:B0=9;if(b==9){c+=4;b+=4;}print(c,b);"
                    "c-=4;b-=9;print(c,b,b+10 in B0,base(b+10),b+10);")
        expected.extend(["10 7", "6 2 false 12 8"])
        types.append("type Reset is int[1..100]{underflow=>respawn(50);overflow=>clamp;};"
                     "type Even is int[0..10] where value%2==0=>respawn(4);")
        helpers = ("fn reset(raw:int)->Reset{return Reset(raw);}"
                   "fn even(raw:int)->Even{return Even(raw);}")
        rows.append("print(reset(-1),reset(101),even(7));")
        expected.append("50 100 4")
        self.src.write_text("".join(types)+helpers+"fn main(){"+"".join(rows)+"}", encoding="utf-8")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode),
                                 ("\n".join(expected)+"\n").encode())

    def test_custom_corrections_at_every_level(self):
        self.src.write_text("""type Money is int[0..10000]{
                underflow=>0;
                overflow=>value/2;
            };
            type Masked is int[0..10]{overflow=>value/(value-5);};
            fn normalize(raw:int[5..20])->Masked{return Masked(raw);}
            fn main(){print(Money(-1),Money(15000),normalize(5));}""")
        for mode in ["--interpret", *LEVELS]:
            with self.subTest(mode=mode):
                self.assertEqual(self.cli("kakoi", "run", self.src, mode), b"0 7500 5\n")

    def test_generated_arithmetic(self):
        seed = int(os.getenv("KAKOI_SEED", "317"))
        count = int(os.getenv("KAKOI_ARITH_CASES", "24"))
        self.assertTrue(0 < seed < 2**64 and 1 <= count <= 4096)
        rows = list(generated_rows(seed, count))
        for start in range(0, count, 32):
            batch = rows[start:start+32]
            def source(group):
                return ("".join(r[0] for r in group) + "fn main(){" +
                        "".join(r[1] for r in group) + "}").encode()
            self.src.write_bytes(source(batch))
            for mode in ["--interpret", *LEVELS]:
                with self.subTest(seed=seed, start=start, mode=mode):
                    got = self.cli("kakoi", "run", self.src, mode).splitlines(keepends=True)
                    self.assertEqual(len(got), len(batch))
                    for i, (row, line) in enumerate(zip(batch, got)):
                        self.assertEqual(line, row[2], f"seed={seed} case={start+i} source={source([row])!r}")


if __name__ == "__main__":
    unittest.main()
