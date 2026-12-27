# Getting started {#first-program}

The clock is a complete `.koi` program. Its `Hour` type wraps a write past 23 back to 0, so the behavior at midnight is explicit in the type declaration.

## Prepare the compiler {#prepare-compiler}

Follow the [installation guide](/Kakoi/en/setup/), then work from the repository root so the example path below is available.

## Source {#source}

```text
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);
}
```

The file is [examples/clock.koi](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/clock.koi). Check it first, then run the interpreter and native backend.

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

## Expected result {#expected-result}

Both runs print `Saku 0`. The `check` command succeeds without output. Continue with the [reservation tutorial](/Kakoi/en/learn/reservation/) to construct a valid record and correct a rejected interval.
