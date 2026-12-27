# First program

This lesson now lives in [Getting started](/Kakoi/en/learn/getting-started/#first-program). This compatibility page keeps the original source and result available for existing links.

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

Run `kakoi check examples/clock.koi`, then execute it with `kakoi run examples/clock.koi --interpret` or `kakoi run examples/clock.koi -O0`.

## Expected result {#expected-result}

Both execution modes print `Saku 0`; a successful check has no output. Continue in [Getting started](/Kakoi/en/learn/getting-started/#first-program) for the maintained lesson.
