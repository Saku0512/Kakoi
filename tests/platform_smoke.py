"""Exercise an installed compiler and runtime on the actual native host."""
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
SUFFIX = ".exe" if os.name == "nt" else ""
ARCHIVE = "kakoi_runtime.lib" if os.name == "nt" else "libkakoi_runtime.a"


def run(*argv, cwd, env, expected=0):
    result = subprocess.run(argv, cwd=cwd, env=env, capture_output=True, timeout=90)
    assert result.returncode == expected, (argv, result.returncode, result.stdout, result.stderr)
    return result


def same_execution(driver, source, *, cwd, env, expected, seed=None):
    common = ("--seed", seed) if seed is not None else ()
    reference = run(driver, "run", source, "--interpret", *common,
                    cwd=cwd, env=env, expected=expected)
    for level in range(4):
        actual = run(driver, "run", source, f"-O{level}", *common,
                     cwd=cwd, env=env, expected=expected)
        assert (actual.stdout, actual.stderr) == (reference.stdout, reference.stderr), (
            source, level, reference, actual)
    return reference


def required_components(driver, place, env):
    invalid = place / "missing tools"
    broken = {**env, "KAKOI_LLVM_BIN": str(invalid), "CC": str(invalid / "cc"),
              "KAKOI_RUNTIME": str(invalid / ARCHIVE)}
    report = run(driver, "doctor", cwd=place, env=broken, expected=5).stderr
    for text in (b"opt:", b"llc:", b"linker:", b"runtime:", b"To fix"):
        assert text in report, (text, report)
    if os.name == "nt":
        assert b"MSVC toolchain" in report, report

    # A named, executable LLVM tool can still belong to another host. The
    # process launch error must explain how to select matching host tools.
    foreign = place / "foreign llvm"
    foreign.mkdir()
    for name in ("opt", "llc"):
        tool = foreign / (name + (".exe" if os.name == "nt" else ""))
        tool.write_bytes(b"\x7fELF\x02\x01\x01" + b"\x00" * 57)
        if os.name != "nt":
            tool.chmod(0o755)
    report = run(driver, "doctor", cwd=place,
                 env={**env, "KAKOI_LLVM_BIN": str(foreign)}, expected=5).stderr
    assert b"host OS and architecture" in report, report


def no_glibc_dependency(driver, executable, archive, *, cwd, env):
    version = run(driver, "--version", cwd=cwd, env=env).stdout.decode()
    if sys.platform != "linux" or "musl" not in version:
        return
    for path in (driver, executable, archive):
        dynamic = run("readelf", "-d", path, cwd=cwd, env=env).stdout
        versions = run("readelf", "--version-info", path, cwd=cwd, env=env).stdout
        assert b"libc.so.6" not in dynamic, (path, dynamic)
        # A version named GLIBC_2.0 can be provided by libgcc_s itself on
        # Alpine ARM64. Only a version requirement owned by libc.so.6 is a
        # glibc runtime dependency.
        assert b"File: libc.so.6" not in versions, (path, versions)
        if path != archive:
            headers = run("readelf", "-l", path, cwd=cwd, env=env).stdout
            assert b"ld-linux" not in headers, (path, headers)


def deployment_baseline(driver, executable, *, cwd, env):
    if sys.platform != "darwin":
        return
    for path in (driver, executable):
        build = run("xcrun", "vtool", "-show-build", path, cwd=cwd, env=env).stdout
        assert b"sdk" in build and (
            b"cmd LC_BUILD_VERSION" in build and b" minos " in build
            or b"cmd LC_VERSION_MIN_MACOSX" in build and b" version " in build
        ), (path, build)
        print(f"Mach-O deployment {path.name}: {build.decode().strip()}", flush=True)


def main():
    products = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="kakoi native ") as directory:
        place = Path(directory) / "インストール with spaces"
        binary = place / "bin"
        library = place / "lib" / "kakoi"
        binary.mkdir(parents=True)
        library.mkdir(parents=True)
        for name in ("kakoi", "kakoic"):
            shutil.copy2(products / (name + SUFFIX), binary)
        shutil.copy2(products / ARCHIVE, library)
        env = os.environ.copy()
        env.pop("KAKOI_RUNTIME", None)
        env.pop("KAKOI_TEST_RANKS", None)
        driver = binary / ("kakoi" + SUFFIX)
        compiler = binary / ("kakoic" + SUFFIX)
        version = run(driver, "--version", cwd=place, env=env).stdout.decode().strip()
        print(f"Native qualification: {version}; host={platform.platform()}; "
              f"libc={platform.libc_ver()}; python={platform.python_version()}", flush=True)
        src = place / "時計 with spaces.koi"
        src.write_bytes((ROOT / "examples" / "clock.koi").read_bytes())
        assert b"Native link check passed" in run(driver, "doctor", cwd=place, env=env).stdout
        assert run(driver, "check", src, cwd=place, env=env).returncode == 0
        assert same_execution(driver, src, cwd=place, env=env, expected=0).stdout == b"Saku 0\n"
        run(driver, "build", src, cwd=place, env=env)
        output = src.with_suffix(SUFFIX)
        assert run(output, cwd=place, env=env).stdout == b"Saku 0\n"
        no_glibc_dependency(driver, output, library / ARCHIVE, cwd=place, env=env)
        deployment_baseline(driver, output, cwd=place, env=env)
        run(compiler, src, "--emit", "obj", cwd=place, env=env)
        assert src.with_suffix(".obj" if os.name == "nt" else ".o").is_file()

        draw = place / "選択 with spaces.koi"
        draw.write_text("fn main() { print(?bool); }\n", encoding="utf-8")
        for ranks, expected in (("0", b"false\n"), ("1", b"true\n")):
            env["KAKOI_TEST_RANKS"] = ranks
            assert run(driver, "run", draw, cwd=place, env=env).stdout == expected
            assert run(driver, "run", draw, "--interpret", cwd=place, env=env).stdout == expected
        env["KAKOI_TEST_RANKS"] = "invalid"
        assert run(driver, "run", draw, "--seed", "0", cwd=place, env=env).stdout == b"true\n"
        assert run(driver, "run", draw, "--seed", "0", "--interpret", cwd=place, env=env).stdout == b"true\n"
        env.pop("KAKOI_TEST_RANKS")
        assert run(driver, "run", draw, cwd=place, env=env).stdout in (b"true\n", b"false\n")

        scalar = place / "native scalars.koi"
        scalar.write_text(
            "type Color is enum{Z,A};"
            "fn step(x:float)->float{return x+0.5;}"
            "fn main(){let f:float=step(1.5);let n:float=0.0/0.0;"
            "print(f,f<3.0,!false,'A'<'B',Color.Z>Color.A,n,n!=n,-0.0/2.0,"
            "18446744073709551615);if(f>1.0){print(true);}else{print(false);}}",
            encoding="utf-8")
        assert same_execution(driver, scalar, cwd=place, env=env, expected=0).stdout == (
            b"2.0 true true true true NaN true -0.0 18446744073709551615\ntrue\n")

        battle = place / "戦闘 with spaces.koi"
        battle.write_bytes((ROOT / "examples" / "battle.koi").read_bytes())
        assert run(driver, "check", battle, cwd=place, env=env).returncode == 0
        replay = same_execution(driver, battle, cwd=place, env=env, expected=0, seed="2026")
        assert replay.stdout == (b"Turn 1 damage 4 HP 21\nTurn 2 damage 6 HP 15\n"
                                 b"Turn 3 damage 5 HP 10\nTurn 4 damage 2 HP 8\n"
                                 b"Turn 5 damage 1 HP 7\nSurvived\n")

        functions = place / "関数 with spaces.koi"
        functions.write_text(
            "type Digit is int[0..9]=>wrap;"
            "fn even(n:int)->bool{if(n==0){return true;}return odd(n-1);}"
            "fn odd(n:int)->bool{if(n==0){return false;}return even(n-1);}"
            "fn digit(n:Digit)->Digit{for(i in int[1..1000000000000000]){return n+10;}}"
            "fn main(){print(odd(8),even(8),digit(12),\"海\",18446744073709551616);}",
            encoding="utf-8")
        assert same_execution(driver, functions, cwd=place, env=env, expected=0).stdout == (
            "false true 2 海 18446744073709551616\n".encode())

        functions.write_text(
            "fn f(n:int)->int{for(i in int[1..0]){return 99;}"
            "for(i in int[3]){if(n>0){return i;}}return 0;}"
            "fn main(){print(f(1),f(0));}", encoding="utf-8")
        assert same_execution(driver, functions, cwd=place, env=env, expected=0).stdout == b"3 0\n"

        functions.write_text(
            "fn f(n:int)->int{return n+?int[1..3];}"
            "fn main(){print(f(?int[0..2]),f(?int[0..2]));}", encoding="utf-8")
        same_execution(driver, functions, cwd=place, env=env, expected=0, seed="2026")

        # Mix a native integer and boolean with a staged aggregate argument.
        # This exercises the typed private ABI on every qualified host.
        functions.write_text(
            'fn step(n:int,b:bool,s:string)->int{'
            'if(b){print(s);return n+1;}return n-1;}'
            'fn main(){print(step(7,true,"A"),step(7,false,"B"));}',
            encoding="utf-8")
        assert same_execution(driver, functions, cwd=place, env=env, expected=0).stdout == (
            b"A\n8 6\n")

        # Packed scalar arrays/records, a shared array and a loop-invariant
        # Boolean use the same layout and update semantics on all seven hosts.
        aggregates = place / "aggregates with spaces.koi"
        aggregates.write_text(
            "type Pair is struct{x:int;y:bool;};"
            "fn main(){let x:bool=?bool;let mut a:array<int>=[1,2,3];"
            "let old:array<int>=a;a[1]=9;print(a,old);"
            "let mut p:Pair={x:4,y:true};let q:Pair=p;p.x=7;print(p,q);"
            "for(i in int[1..3]){print(!x,i);}}", encoding="utf-8")
        env["KAKOI_TEST_RANKS"] = "0"
        assert same_execution(driver, aggregates, cwd=place, env=env, expected=0).stdout == (
            b"[1, 9, 3] [1, 2, 3]\n{7, true} {4, true}\n"
            b"true 1\ntrue 2\ntrue 3\n")
        env.pop("KAKOI_TEST_RANKS")

        functions.write_text(
            "fn first()->int{for(i in int[1..1000000000000000]){"
            "for(j in int[3..4]){let ignored:bool=?bool;"
            "if(i==2 && j==3){return i*10+j;}}}return 0;}"
            "fn main(){print(first(),?bool);}", encoding="utf-8")
        env["KAKOI_TEST_RANKS"] = "0,1,0,1"
        assert same_execution(driver, functions, cwd=place, env=env, expected=0).stdout == b"23 true\n"
        env.pop("KAKOI_TEST_RANKS")
        assert same_execution(driver, functions, cwd=place, env=env, expected=0, seed="2026").stdout.startswith(b"23 ")

        for source in (
            "fn f(x:int[0..1])->int{return 99;}"
            "fn main(){let y:int[0..1]=f(0);print(y);}",
            "fn f(x:int)->int[0..1]{return x;}fn main(){print(f(99));}",
        ):
            functions.write_text(source, encoding="utf-8")
            diagnostic = run(driver, "check", functions, cwd=place, env=env, expected=1)
            assert b"MissingEvidence" in diagnostic.stderr, diagnostic
            for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
                outcome = run(driver, "run", functions, mode, cwd=place, env=env, expected=1)
                assert outcome.stdout == b"" and b"MissingEvidence" in outcome.stderr, outcome

        failure = place / "失敗 with spaces.koi"
        failure.write_text('fn main(){print(?int[0..255]);print("partial",6/?int[0..1],?bool);}',
                           encoding="utf-8")
        failed = same_execution(driver, failure, cwd=place, env=env, expected=1, seed="1")
        assert failed.stdout == b"193\n" and b"ZeroDivisor" in failed.stderr

        failure.write_text('fn f()->int{print("before");return 1/?int[0..1];}'
                           'fn main(){print(f());}', encoding="utf-8")
        env["KAKOI_TEST_RANKS"] = "0"
        failed = same_execution(driver, failure, cwd=place, env=env, expected=1)
        assert failed.stdout == b"before\n" and b"ZeroDivisor" in failed.stderr
        env.pop("KAKOI_TEST_RANKS")

        invalid = place / "無効 with spaces.koi"
        invalid.write_text("fn main(){let x:int[0..1]=2;}", encoding="utf-8")
        check = run(driver, "check", invalid, "--diagnostic-format=json",
                    cwd=place, env=env, expected=1)
        assert b'"code":"ConstraintViolation"' in check.stderr, check.stderr
        for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
            result = run(driver, "run", invalid, mode, "--diagnostic-format=json",
                         cwd=place, env=env, expected=1)
            assert (result.stdout, result.stderr) == (check.stdout, check.stderr), mode

        required_components(driver, place, env)

        original = src.read_bytes()
        run(driver, "build", src, "-o", src, cwd=place, env=env, expected=5)
        assert src.read_bytes() == original
        formatted = place / "整形 source.koi"
        formatted.write_text("fn main(){print(1);}\n", encoding="utf-8")
        run(driver, "fmt", formatted, cwd=place, env=env)
        assert formatted.read_text(encoding="utf-8") == "fn main() {\n    print(1);\n}\n"
        assert not list(place.rglob(".kakoi-*"))
    print("Installed native smoke passed")


if __name__ == "__main__":
    main()
