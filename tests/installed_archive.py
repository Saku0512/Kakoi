"""Run from an empty working directory with only the relocated installation.

This fixture is copied outside the checkout. It deliberately uses only the
standard library and the installed binaries, runtime and examples.
"""
import json
import os
from pathlib import Path
import subprocess
import sys


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def check_diagnostic(diagnostic, source, code="ConstraintViolation", span=None, stdout=b""):
    record = json.loads(diagnostic.stderr.decode("utf-8"))
    require(diagnostic.stdout == stdout and diagnostic.stderr.endswith(b"\n")
            and diagnostic.stderr.count(b"\n") == 1 and isinstance(record, dict)
            and record.get("version") == 1 and record.get("severity") == "error"
            and record.get("code") == code and record.get("file") == str(source)
            and (span is None or record.get("span") == span),
            diagnostic)
    return record


def check_text(result, source, label, start, end, code="WrongArity"):
    # The single-line fixture uses one-based byte columns. Excerpts, notes
    # and hints are indented, while each primary diagnostic starts at column 1.
    headers = [line for line in result.stderr.decode("utf-8").splitlines()
               if line and not line.startswith("  ")]
    prefix = "エラー " if label == "バイト" else ""
    expected = f"{source}:1:{start + 1}: {prefix}{code} [{label} {start}..{end}]: "
    require(len(headers) == 1 and headers[0].startswith(expected), result)


def reservations(driver, run, prefix):
    examples = prefix / "examples"
    accepted = examples / "reservation.koi"
    expected = (
        b"confirmed 101 7 Saku 540 600\n"
        b"accepted 101 7 Saku 540 600\n"
        b"rejected\n"
        b"rejected\n"
    )
    run(driver, "fmt", "--check", accepted)
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", accepted, mode)
        require(result.stdout == expected and not result.stderr, result)

    rejected = {
        "reservation-reversed.koi": "ConstraintViolation",
        "reservation-empty.koi": "ConstraintViolation",
        "reservation-name.koi": "ConstraintViolation",
        "reservation-swapped-ids.koi": "WrongType",
    }
    flag = "--diagnostic-format=json"
    for name, code in rejected.items():
        source = examples / "rejected" / name
        records = []
        for declarations in ((), ("--declarations",)):
            result = run(driver, "check", *declarations, source, flag, status=1)
            parsed = [json.loads(line) for line in result.stderr.splitlines()]
            require(parsed and parsed[0]["code"] == code and not result.stdout, result)
            localized = run(
                driver, "check", *declarations, source, "--lang", "ja", flag, status=1,
            )
            require(localized.stderr == result.stderr and not localized.stdout, localized)
            records.append(parsed[0])
        require(records[0]["code"] == records[1]["code"]
                and records[0]["span"] == records[1]["span"], records)
        english = run(driver, "check", source, "--lang", "en", status=1)
        japanese = run(driver, "check", source, "--lang", "ja", status=1)
        require(code.encode() in english.stderr and code.encode() in japanese.stderr
                and b"\xe3\x82\xa8\xe3\x83\xa9\xe3\x83\xbc" in japanese.stderr,
                (english, japanese))
    for code in set(rejected.values()):
        explanation = run(driver, "explain", code)
        require(explanation.stdout.startswith(code.encode() + b"\n")
                and b"Example: " in explanation.stdout and not explanation.stderr, explanation)

    session = (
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
    recovered = run(driver, "repl", data=session, status=1)
    require(recovered.stdout == b"101\nConfirmed\n"
            and recovered.stderr.count(b"WrongType") == 2
            and b"'room' expects RoomId" in recovered.stderr
            and b"'user' expects UserId" in recovered.stderr,
            recovered)


def v040_scenarios(driver, run, prefix):
    examples = prefix / "examples"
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
    modes = ("--interpret", "-O0", "-O1", "-O2", "-O3")
    for name, expected in accepted.items():
        source = examples / name
        run(driver, "fmt", "--check", source)
        for mode in modes:
            result = run(driver, "run", source, mode)
            require(result.stdout == expected and not result.stderr, result)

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
        diagnostics = []
        for mode in modes:
            result = run(
                driver, "run", source, mode, "--diagnostic-format=json", status=1,
            )
            record = check_diagnostic(result, source, code)
            require(record.get("phase") in (6, 7), result)
            diagnostics.append(result.stderr)
        require(len(set(diagnostics)) == 1, diagnostics)


def function_tools(driver, run):
    # Write only to the external work directory. Keep the installed tree intact.
    source = Path.cwd() / "関数 fragment.koi"
    fragment = b"fn twice(n:int)->int{return n+n;} // double\n"
    formatted = b"fn twice(n: int) -> int {\n    return n + n;\n}  // double\n"
    source.write_bytes(fragment)
    print(json.dumps({"file": source.name, "source": fragment.decode()}), flush=True)
    fmt = (driver, "fmt", "--declarations", source)
    run(*fmt, "--check", status=6)
    require(source.read_bytes() == fragment, "fmt --check rewrote the fragment")
    for _ in range(2):
        run(*fmt)
        require(source.read_bytes() == formatted, "unstable function layout or lost comment")
    run(*fmt, "--check")
    run(driver, "check", "--declarations", source)
    flag = "--diagnostic-format=json"
    output = source.with_suffix(driver.suffix)
    eof = {"start": len(formatted), "end": len(formatted)}
    for command in (("check",), ("build", "-o", output), ("run", "--interpret"), ("run", "-O3")):
        error = run(driver, *command, source, flag, status=1)
        check_diagnostic(error, source, "InvalidEntry", eof)
        require(not output.exists(), "generated an executable for a declaration fragment")

    for declaration in (fragment, formatted):
        accepted = run(driver, "repl", data=declaration + b"twice(21)\n")
        require(accepted.stdout == b"42\n" and not accepted.stderr, accepted)

    # A non-ASCII prefix distinguishes UTF-8 byte offsets from character counts.
    bad = "/* 海 */ fn id(x:int)->int{return id();}\n".encode()
    source.write_bytes(bad)
    print(json.dumps({"file": source.name, "source": bad.decode()}), flush=True)
    start = bad.index(b"id()")
    end = start + len(b"id")
    diagnostic = run(driver, "check", "--declarations", source, flag, status=1)
    check_diagnostic(diagnostic, source, "WrongArity", {"start": start, "end": end})
    for lang, label in (("en", "bytes"), ("ja", "バイト")):
        args = (driver, "check", "--declarations", source, "--lang", lang)
        text = run(*args, status=1)
        require(not text.stdout, text)
        check_text(text, source, label, start, end)
        record = run(*args, flag, status=1)
        require(not record.stdout and record.stderr == diagnostic.stderr, record)
    rejected = run(*fmt, flag, status=1)
    require(not rejected.stdout and rejected.stderr == diagnostic.stderr and source.read_bytes() == bad,
            rejected)
    explanation = run(driver, "explain", "WrongArity")
    require(explanation.stdout.startswith(b"WrongArity") and b"Example: " in explanation.stdout
            and not explanation.stderr, explanation)

    # Reject the bad submission without losing the previous definition.
    session = run(driver, "repl", data=formatted + bad + b"twice(21)\n", status=1)
    require(session.stdout == b"42\n", session)
    check_text(session, "<repl>", "bytes", start, end)


def call_frames(driver, run):
    help_text = run(driver, "explain", "RecursionLimit")
    reason, label, example = help_text.stdout.partition(b"Example: ")
    require(reason.startswith(b"RecursionLimit\n") and b"256" in reason and b"main" in reason
            and label and not help_text.stderr, help_text)
    demo = Path.cwd() / "countdown.koi"
    demo.write_bytes(example)

    # main + n + 1 frames, including the base case. Read saved only after
    # returning from the other function, then reuse the full depth twice.
    mutual = (
        "fn left(n:int,x:int)->int{if(n==0){return x;}let saved:int=n;return right(n-1,x)+saved;}\n"
        "fn right(n:int,x:int)->int{if(n==0){return x;}let saved:int=n;return left(n-1,x)+saved;}\n"
    )
    success = Path.cwd() / "frames-256.koi"
    failure = Path.cwd() / "frames-257.koi"
    success.write_bytes((
        "type Digit is int[0..9]=>wrap;\n"
        "fn mark(n:int)->int{print(n);return n+?int[1..6];}\n"
        "fn pair(a:Digit,b:Digit)->Digit{print(a,b);return a+b;}\n"
        "fn echo(n:int,s:string)->string{if(n==0){return s;}return echo(n-1,s);}\n"
        + mutual
        + 'fn main(){if(false){print(?int[1..6]);}print(pair(mark(10),mark(20)));'
        'print(echo(254,"海"),left(254,18446744073709551616),right(254,0));}\n'
    ).encode())
    failure.write_bytes((
        mutual + 'fn main(){print("before");print("partial",left(255,0));print("after");}\n'
    ).encode())
    for src in (demo, success, failure):
        print(json.dumps({"file": src.name, "source": src.read_text("utf-8")}), flush=True)

    result = run(driver, "run", demo, "--interpret")
    require(result.stdout == b"0\n" and not result.stderr, result)
    total = sum(range(255))
    expected = f"10\n20\n4 6\n0\n海 {2**64 + total} {total}\n".encode()
    message = "Kakoi runtime error: RecursionLimit"
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", success, mode, "--seed", "2026")
        require(result.stdout == expected and not result.stderr, result)
        failed = run(driver, "run", failure, mode, status=1)
        require(failed.stdout == b"before\n" and failed.stderr == (message + "\n").encode(), failed)
        error = run(driver, "run", failure, mode, "--diagnostic-format=json", status=1)
        record = check_diagnostic(error, failure, "DriverError", stdout=b"before\n")
        require(record.get("message") == message and record["span"] is None
                and record["phase"] is None, error)


def guarded_calls(driver, run):
    source = Path.cwd() / "guarded.koi"
    bad = "/* 海 */ fn f(n:int)->int[0]{if(n>0){return n;}return 0;}\n".encode()
    start = bad.index(b"n;")
    span = {"start": start, "end": start + 1}
    flag = "--diagnostic-format=json"
    output = source.with_suffix(driver.suffix)
    source.write_bytes(bad)
    print(json.dumps({"file": source.name, "source": bad.decode()}), flush=True)
    args = (driver, "check", "--declarations", source)
    error = run(*args, flag, status=1)
    record = check_diagnostic(error, source, "MissingEvidence", span)
    require(record.get("phase") == 7, error)
    for lang, label in (("en", "bytes"), ("ja", "バイト")):
        text = run(*args, "--lang", lang, status=1)
        require(not text.stdout, text)
        check_text(text, source, label, start, start + 1, "MissingEvidence")
        localized = run(*args, "--lang", lang, flag, status=1)
        require(not localized.stdout and localized.stderr == error.stderr, localized)

    # Even an uncalled body must fail before lowering or writing an executable.
    source.write_bytes(bad + b"fn main(){}\n")
    print(json.dumps({"file": source.name, "source": source.read_text("utf-8")}), flush=True)
    for command in (("check",), ("build", "-o", output), ("run", "--interpret"), ("run", "-O3")):
        rejected = run(driver, *command, source, flag, status=1)
        require(not rejected.stdout and rejected.stderr == error.stderr, rejected)
        require(not output.exists(), "generated a binary despite missing evidence")

    # Discarding a result still evaluates both arguments. A return must
    # skip the later draw and every remaining rank of the outer interval.
    success = Path.cwd() / "returns.koi"
    success.write_bytes((
        "type D is int[0..9]=>wrap;type C is int[0..9]=>clamp;type B is int[0..9]=>bounce;\n"
        "fn main(){pair(mark(10),mark(20));print(first(7),first(12),?int[1..6]);"
        "print(w(12),c(12),b(12),koi_v1_add(41));"
        "print(ends(-1),ends(5),ends(12),other('b'),word(\"a\"));}\n"
        "fn ends(n:int)->int[0|9]{if(n in int[1..8]){return 0;}let d:C=n;return base(d);}\n"
        "fn other(c:char['a'..'b'])->char['b']{if(c in char['a']){return 'b';}return c;}\n"
        'fn word(s:string)->string[len:1,prefix:"a"]{'
        'if(s in string[len:1] && s in string[prefix:"a"]){return s;}return "a";}\n'
        "fn mark(n:int)->int{print(n);return n+?int[1..6];}\n"
        "fn pair(a:int,b:int)->int{print(a,b);return a+b;}\n"
        "fn first(n:int)->int[0..9]{for(i in int[1..100000000000000000000]){"
        "for(j in int[1]){if(n in int[0..9]){return n;}else{return 0;}}"
        "print(?int[1..6]);}return 0;}\n"
        "fn w(x:D)->D{print(x);return x+10;}\n"
        "fn c(x:C)->C{print(x);return x+10;}\n"
        "fn b(x:B)->B{print(x);return x+10;}\n"
        "fn koi_v1_add(x:int)->int{return x+1;}\n"
    ).encode())
    failure = Path.cwd() / "nested-failure.koi"
    failure.write_bytes(
        b'fn main(){print(?int[0..255]);print("partial",outer());}\n'
        b"fn outer()->int{for(i in int[1]){return inner();}}\n"
        b"fn inner()->int{return 6/?int[0..1];}\n"
    )
    for src in (success, failure):
        print(json.dumps({"file": src.name, "source": src.read_text("utf-8")}), flush=True)
    expected = b"10\n20\n14 26\n7 0 5\n2\n9\n6\n2 9 2 42\n0 0 9 b a\n"
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", success, mode, "--seed", "2026")
        require(result.stdout == expected and not result.stderr, result)
        failed = run(driver, "run", failure, mode, "--seed", "1", status=1)
        require(failed.stdout == b"193\n" and b"ZeroDivisor" in failed.stderr, failed)
        if mode == "--interpret":
            reference = failed.stderr
        else:
            require(failed.stderr == reference, failed)


def recursive_choices(driver, run):
    # The two recursive calls share one stream. The first argument must still
    # own all of its bytes when the second and third calls have unwound.
    source = Path.cwd() / "再帰 choices.koi"
    source.write_bytes((
        "type Digit is int[0..9]=>wrap;\n"
        "fn pick(n:int)->Digit{if(n==0){return ?int[0..9];}"
        "let saved:int=n;let x:Digit=pick(n-1);return x+saved;}\n"
        "fn echo(n:int,s:string)->string{if(n==0){return s;}return echo(n-1,s);}\n"
        'fn main(){if(false){print(?bool);}print("start");'
        'print(echo(4,"海\\u{0}x"),pick(3),pick(2),?bool);}\n'
    ).encode())
    print(json.dumps({"file": source.name, "source": source.read_text("utf-8")}), flush=True)
    run(driver, "check", source)
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        if mode == "--interpret":
            command = (driver, "run", source, mode)
        else:
            binary = source.with_name(f"再帰 {mode}{driver.suffix}")
            run(driver, "build", source, mode, "-o", binary)
            command = (binary,)
        good = run(*command, ranks="8,3,1")
        require(good.stdout == "start\n海\x00x 4 6 true\n".encode() and not good.stderr, good)
        short = run(*command, ranks="8", status=1)
        require(short.stdout == b"start\n"
                and short.stderr == b"Kakoi runtime error: ChoiceExhausted\n", short)


def records(driver, run):
    source = Path.cwd() / "記録 海.koi"
    source.write_text(
        "type Hour is int[0..23]=>wrap;type Clock is struct{hour:Hour;label:string;};"
        "type Dash is struct{clock:Clock;ready:bool;};"
        "fn select(p:Dash, b:bool)->Dash{if(b){return p;}"
        "return {ready:p.ready,clock:{label:p.clock.label,hour:p.clock.hour+24}};}"
        "fn main(){let p:Dash={ready:true,clock:{label:\"海\",hour:24}};"
        "let q:Dash=select(p,false);print(q.clock.hour,q.clock.label,q.ready);}",
        encoding="utf-8",
    )
    run(driver, "check", source)
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", source, mode)
        require(result.stdout == "0 海 true\n".encode() and not result.stderr, result)


def string_constraints(driver, run):
    source = Path.cwd() / "文字列 constraints.koi"
    source.write_text(
        "type C is (char['a'..'z'] | char['猫'|'🌙']) \\ char['q'];"
        "type S is string[chars:C,pattern:/(a|猫|🌙)+/];"
        "fn valid(s:string)->bool{return s in S;}"
        'fn main(){print(valid("a猫🌙"),valid("b"),valid("q"),valid(""));}',
        encoding="utf-8",
    )
    limited = Path.cwd() / "pattern limit.koi"
    limited.write_text(
        "type S is string[pattern:/a{999999999999999999999}/];"
        "fn valid(s:string)->bool{return s in S;}"
        'fn main(){print(valid("a"));}', encoding="utf-8",
    )
    short = Path.cwd() / "pattern short.koi"
    short.write_text(
        "type S is string[pattern:/a{999999999999999999999}/];"
        "type R is struct{a:int[0];z:S;};"
        "fn valid(a:int,z:string)->bool{return {a:a,z:z} in R;}"
        'fn main(){print(valid(1,"a"));}', encoding="utf-8",
    )
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", source, mode)
        require(result.stdout == b"true false false false\n" and not result.stderr, result)
        result = run(driver, "run", short, mode)
        require(result.stdout == b"false\n" and not result.stderr, result)
        result = run(driver, "run", limited, mode, status=4)
        require(not result.stdout and result.stderr == b"Kakoi runtime error: ResourceLimit\n", result)


def closed_predicates(driver, run):
    source = Path.cwd() / "closed-predicates.koi"
    source.write_text(
        "type Positive is int[0..10] where value>0;"
        "type Small is Positive[1..5] where value<5;"
        "type R is struct{a:int;b:int;} where value.a<value.b;"
        "fn keep(raw:struct{a:int;b:int;}){if(raw in R){let r:R=raw;print(r.a,r.b);}}"
        "fn main(){keep({a:3,b:4});keep({a:4,b:3});}", encoding="utf-8",
    )
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        result = run(driver, "run", source, mode)
        require(result.stdout == b"3 4\n" and not result.stderr, result)


def exercise(prefix, target):
    suffix = ".exe" if os.name == "nt" else ""
    driver = prefix / "bin" / ("kakoi" + suffix)
    compiler = prefix / "bin" / ("kakoic" + suffix)
    env = os.environ.copy()
    for key in ("KAKOI_RUNTIME", "KAKOI_TEST_RANKS", "CARGO_TARGET_DIR", "GITHUB_WORKSPACE"):
        env.pop(key, None)

    def run(*args, status=0, data=None, ranks=None):
        entry = {"argv": list(map(str, args)), "expected_exit": status}
        child_env = env.copy()
        if ranks is not None:
            child_env["KAKOI_TEST_RANKS"] = entry["KAKOI_TEST_RANKS"] = ranks
        if data is not None:
            entry["stdin"] = data.decode("utf-8")
        print(json.dumps(entry), flush=True)
        result = subprocess.run(args, env=child_env, input=data, capture_output=True, timeout=90)
        require(result.returncode == status, result)
        return result

    for command in (driver, compiler):
        require(f"| {target} |".encode() in run(command, "--version").stdout, command)
        require(f"Usage: {command.stem} ".encode() in run(command, "--help").stdout, command)
    require(b"Native link check passed" in run(driver, "doctor").stdout, "doctor failed")
    function_tools(driver, run)
    call_frames(driver, run)
    guarded_calls(driver, run)
    recursive_choices(driver, run)
    records(driver, run)
    string_constraints(driver, run)
    closed_predicates(driver, run)
    reservations(driver, run, prefix)
    v040_scenarios(driver, run, prefix)

    clock = prefix / "examples/clock.koi"
    battle = prefix / "examples/battle.koi"
    total = prefix / "examples/sum.koi"
    functions = prefix / "examples/functions.koi"
    invalid = Path.cwd() / "範囲 error.koi"
    invalid.write_bytes(b"fn main(){let x:int[0..1]=2;}")
    failure = Path.cwd() / "実行 error.koi"
    failure.write_bytes(b'fn main(){print(?int[0..255]);print("partial",6/?int[0..1],?bool);}')
    for src in (clock, battle, total, functions, invalid, failure):
        print(json.dumps({"file": src.name, "source": src.read_text("utf-8")}), flush=True)
    for src in (clock, battle, total, functions, failure):
        run(driver, "check", src)
    diagnostic = run(driver, "check", invalid, "--diagnostic-format=json", status=1)
    check_diagnostic(diagnostic, invalid)
    replay = (b"Turn 1 damage 4 HP 21\nTurn 2 damage 6 HP 15\nTurn 3 damage 5 HP 10\n"
              b"Turn 4 damage 2 HP 8\nTurn 5 damage 1 HP 7\nSurvived\n")
    for mode in ("--interpret", "-O0", "-O1", "-O2", "-O3"):
        if mode != "--interpret":
            output = Path.cwd() / ("時計 " + mode + suffix)
            run(driver, "build", clock, mode, "-o", output)
            built = run(output)
            require(built.stdout == b"Saku 0\n" and not built.stderr, built)
        for src, seed, expected in ((clock, (), b"Saku 0\n"), (battle, ("--seed", "2026"), replay),
                                    (total, (), b"8385\n"), (functions, (), b"120 23 7 42\n")):
            result = run(driver, "run", src, mode, *seed)
            require(result.stdout == expected and not result.stderr, result)
        error = run(driver, "run", invalid, mode, "--diagnostic-format=json", status=1)
        require(not error.stdout and error.stderr == diagnostic.stderr, error)
        failed = run(driver, "run", failure, mode, "--seed", "1", status=1)
        require(failed.stdout == b"193\n" and b"ZeroDivisor" in failed.stderr, failed)
        if mode == "--interpret":
            reference = failed.stderr
        else:
            require(failed.stderr == reference, failed)


if __name__ == "__main__":
    exercise(Path(sys.argv[1]), sys.argv[2])
