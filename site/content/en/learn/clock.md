# First program

The clock is a complete `.koi` program. The `Hour` type wraps a write past 23 back to 0.

## Source

```text
type Hour = int[0..23] => wrap;
type Name = string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);
}
```

The file is [examples/clock.koi](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/clock.koi). Run these commands from the repository root after installing the source compiler.

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

## Expected result

Both runs print `Saku 0`. The `check` command succeeds without output. See the [tutorial](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/tutorial.md) for rejected programs and their corrections.
