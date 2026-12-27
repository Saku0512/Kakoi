# Getting started {#first-program}

## Learning objective {#learning-objective}

Recognize a complete Kakoi source file, check it without running it, and compare interpreted and native execution.

## Prepare the compiler {#prepare-compiler}

Follow the [installation guide](/Kakoi/en/setup/). Work from the repository root so `examples/clock.koi` is available, and confirm the selected build with `kakoi --version`.

Kakoi source is UTF-8 and uses the `.koi` extension. One file forms one module. An executable module has exactly one parameterless `fn main()` whose result is `void`; omitting `->` gives that result automatically.

## Source {#source}

```kakoi
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);
}
```

`type` declarations use `is`. Statements end with semicolons; a function body is braced and has no trailing semicolon. `print` writes its arguments separated by spaces and adds a newline.

## Check and run {#check-and-run}

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

`check` parses, resolves, and validates the whole module without executing it. `--interpret` runs the checked program in the interpreter. `-O0` builds and runs a native executable; `-O1` through `-O3` select higher native optimization levels. Both execution paths must preserve the same observable behavior.

## Expected result {#expected-result}

The successful check is silent. Both runs print `Saku 0`. The addition produces 24, and the write to `hour` applies the `Hour` policy, wrapping it to 0.

## Common mistake {#common-mistake}

Do not omit a semicolon because a line break looks like a terminator. Kakoi has no automatic semicolon insertion, including immediately before `}`.

## Exercise {#exercise}

Change the initial hour to 22 and predict both runs. Then run `kakoi fmt --check examples/clock.koi`; it is silent at exit 0 when formatting is already current.

## Reference {#reference}

See the normative [Programs and expressions](/Kakoi/en/reference/language/#programs-and-expressions) summary and grammar.

## Next chapter {#next}

Continue to [Bindings and values](/Kakoi/en/learn/bindings-and-values/) to understand `let`, `var`, annotations, inference, and nominal identity.
