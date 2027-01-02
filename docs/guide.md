# From midnight to a guarded bonus

For new multi-file work, start with a project:

```sh
kakoi new hello_world
cd hello_world
kakoi run
```

The generated `Kakoi.toml` pins language edition 0.4.0 and `src/main.koi`
prints `Hello, world!`. Declarations are private unless marked `pub`, and every
cross-file name requires an explicit `use`. The examples below remain valid as
single-file edition-0.4.0 programs.

[日本語](guide.ja.md) · [Compiler v0.5.0 candidate compatibility](compatibility.md)

Use the installed `kakoi` from this build. Start in the repository root or the directory you extracted from the Linux archive. In a POSIX shell, enter each command without the leading `$` prompt. For each session, paste the whole input through the closing `KOI`. Run the two failing checks separately if your shell stops on errors.

## 1. What gets stored at midnight?

In [clock.koi](../examples/clock.koi), `hour` starts at 23. Adding 1 gives 24. The write applies the `wrap` policy on `Hour`, so the next read sees 0.

```console
$ kakoi run examples/clock.koi --interpret
Saku 0
```

Check the layout without editing the file. A clean file gives no output and exits with 0. Exit 6 means formatting would change it. Omit `--check` to save the changes.

```console
$ kakoi fmt --check examples/clock.koi
```

## 2. Roll once, then replay

[die.koi](../examples/die.koi) uses `?Die` to draw one value from `int[1..6]`. The seed fixes the choice stream for this build. The interpreter and native executable consume the same first choice.

```console
$ kakoi run examples/die.koi --seed 2026 --interpret
4
```

```console
$ kakoi run examples/die.koi --seed 2026 -O3
4
```

## 3. Check a file identifier

[identifier.koi](../examples/identifier.koi) requires the prefix `id-`, suffix `.koi`, exactly eight Unicode scalar values and 8–10 UTF-8 bytes. The seven ASCII characters take seven bytes. Adding 海 takes the total to ten. Replacing it with 🐚 takes it to eleven. Membership with `in` lets you ask whether the second name fits before storing it.

```console
$ kakoi run examples/identifier.koi --interpret
id-海.koi false
```

The [rejected version](../examples/rejected/identifier.koi) assigns the longer spelling to `file`. Both checks below deliberately exit with 1 and write to stderr. The byte range points to the destination in the source. The value 11 measures the **string**, including its prefix and suffix.

```console
$ kakoi check examples/rejected/identifier.koi
examples/rejected/identifier.koi:4:9: ConstraintViolation [bytes 97..101]: 'file' requires FileId[bytes: 8..10], got 11
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
```

```console
$ kakoi check examples/rejected/identifier.koi --lang ja
examples/rejected/identifier.koi:4:9: エラー ConstraintViolation [バイト 97..101]: 「file」の制約 FileId[bytes: 8..10] を満たしません。検査した文字列の UTF-8 バイト数は 11 です。
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
  = ヒント: 代入先の範囲や文字列の条件を確認し、許される値がない場合は制約を見直してください。
```

Use the code to look up a working example offline. To fix this file, change the initializer to `"id-海.koi"`.

```console
$ kakoi explain ConstraintViolation
ConstraintViolation
The value or all possible candidates violate a constraint. Check the destination constraints and supply an admitted value. If the domain is empty, revise its bounds.
Example: fn main(){let hour:int[0..23]=23;print(hour);}
```

## 4. Why can a roll become a bonus?

[guard.koi](../examples/guard.koi) prints `Bonus::min`, `Bonus::max` and `Bonus::size`. The set `int[2 | 4..5]` contains 2, 4 and 5. The gap at 3 explains the size. Only the true arm of `if (roll in Bonus)` can store the roll in a `Bonus`. Using a fresh draw there would lose that guarantee.

```console
$ kakoi run examples/guard.koi --seed 2026 --interpret
2 5 3
bonus 4 10 7
```

With 4, `9 + base(bonus)` gives 13. On 0 through 10, `clamp` stops at 10 and `bounce` reflects the excess of 3 back to 7. With seed 0 the die rolls 6, so neither conversion runs.

```console
$ kakoi run examples/guard.koi --seed 0 -O2
2 5 3
ordinary 6
```

## 5. Try the same rule interactively

Keep the type and the variable between entries. Declarations and assignments are silent. Only the two expressions print a result. `:reset` clears the session.

```console
$ kakoi repl <<'KOI'
type Position is int[0..10] => bounce;
let mut p: Position = Position(9)
p += 4
p
p in int[4..7]
:reset
:quit
KOI
7
true
```

The [battle](../examples/battle.koi) combines loops and draws in one `fn main()`. Compiler v0.5.0 also executes the specification's five-turn `attack` program, including its user function, set difference and nominal conversions. The conformance and native suites extract that source directly from the specification and replay it with a fixed seed. Finite counted and weighted draws, unique aggregate draws and exact `odds` are available within documented limits.

## 6. Follow a return through a loop

Use a v0.5.0 candidate build for this section. Its workspace version is 0.5.0; use the revision to identify the exact build. In [sum.koi](../examples/sum.koi), `main` prints the result of a call to `sum()`. It adds every integer from 1 through 129 exactly once.

```console
$ kakoi run examples/sum.koi --interpret
8385
```

[functions.koi](../examples/functions.koi) prints four results. The recursive factorial of 5 is 120. The search returns 23 at row 2, column 3, leaving both loops. The next function returns 7 on the first iteration of a huge interval. The last skips an empty range and returns the sole member of a singleton.

```console
$ kakoi run examples/functions.koi -O3
120 23 7 42
```

In the third result, `digitOrZero(first())` passes 7 to a function that accepts any integer and promises a digit. The test `n in int[0..9]` establishes that promise for `return n`. The other path returns 0. Replacing the test with `n >= 0` would admit 10, so even an uncalled definition fails with `MissingEvidence`. A guard on a fresh call does not narrow its argument.

Arguments are evaluated once, left to right. Parameter and result constraints apply at their respective boundaries. Every reachable exit of a value function must return a value. The interpreter and native runtime allow 256 active frames including `main`. Another call fails with `RecursionLimit`.

Use `kakoi check --declarations FILE` to check every body, even without `main`. It produces no executable. Use `kakoi fmt --declarations --check FILE` to check the layout of that fragment. Ordinary checking, building and running require a parameterless, void `main`.

```console
$ kakoi check --declarations examples/functions.koi
```

The REPL retains successful declarations. Define mutually recursive functions in one submission and pass local values as arguments. A function cannot capture the caller's locals.

```console
$ kakoi repl <<'KOI'
fn twice(x:int)->int{return x+x;}
twice(21)
:quit
KOI
42
```

The shared Coq comparison checks selected verdicts and primary diagnostic byte ranges. Installed tests compare program output and controlled draws. These tests provide no general proof of the Rust compiler, LLVM lowering, runtime or generated binaries.

## 7. Calculate an exact prorated charge

[prorated-charge.koi](../examples/prorated-charge.koi) uses exact `rational` arithmetic, checked integer conversion and explicit half-up rounding. The interpreter prints normalized fractions and the final cent amounts without binary floating-point drift.

```console
$ kakoi run examples/prorated-charge.koi --interpret
rate 2999 cents per 60 minutes
below 92969/60 1549
half 2999/2 1500
above 86971/60 1450
bounds 0 65535
```

## 8. Validate and update a booking batch

[booking-batch.koi](../examples/booking-batch.koi) stores reservations in a constrained array, requires sorted distinct room IDs and updates one nested field atomically. The native `-O3` path must produce the same batch as the interpreter.

```console
$ kakoi run examples/booking-batch.koi -O3
rooms [101, 205, 410]
original [{600, Saku, 101, 540, 7}, {660, Mina, 205, 600, 8}, {780, Alex, 410, 720, 9}]
updated [{600, Saku, 101, 540, 7}, {690, Mina, 205, 600, 8}, {780, Alex, 410, 720, 9}]
```
