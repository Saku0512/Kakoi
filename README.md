<p align="center">
  <img src="assets/kakoi.svg" width="128" height="128" alt="Kakoi">
</p>

# Kakoi

English · [日本語](README.ja.md) · [Language specification (Draft 0.2)](docs/language-specification.md)

Kakoi is a statically typed programming language in the design stage. A type defines which values it accepts and what happens when a result falls outside its bounds.

## Proposed syntax

Kakoi source files use the `.koi` extension. In this example, the type of `hour` determines what happens at midnight.

```text
type Hour = int[0..23] => wrap;
type Name = string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
```

`Hour` wraps from 23 to 0. `Name` accepts strings of 1 to 16 Unicode scalar values. The goal is to catch constraint violations at compile time wherever possible and require explicit checks when validity depends on runtime input.

## Check the example in Coq

The [source proof](proofs/SpecProgram.v) checks this exact program against the example in the specification. It proves that the program is type safe and finishes with the values `"Saku"` and `0` in one output event. Run `sh proofs/check.sh` with Coq 8.20.1 and Python 3.9 or later. To include your own file in the [supported subset](docs/type-safety.md#from-utf-8-to-mixed-scalar-bindings), run `sh proofs/check.sh path/to/program.koi`.

## Project status

The [language specification](docs/language-specification.md) describes the proposed rules and examples. There is no compiler release yet.

The [Coq proofs](docs/type-safety.md) establish type safety for a structured subset of Draft 0.2, including recursive calls, stored values, write limits and deadlines. The [scalar binding checker](proofs/Bindings.v) and [interval checker](proofs/SourceFiles.v) connect restricted UTF-8 source files to the execution model. The proofs also cover [binary64 representation and rounding](proofs/Binary64.v). The [attack example](proofs/Showcase.v) has a checked derivation. The proof for all source programs remains open.

English is the default language for the project. A [Japanese README](README.ja.md) is available. Japanese compiler diagnostics are planned.

<p align="center">
  <img src="assets/mascot.png" width="200" height="200" alt="Kakoi’s hermit crab mascot">
</p>
