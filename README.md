# Kakoi

Kakoi is a statically typed programming language in the design stage. A type defines which values it accepts and what happens when a result falls outside its bounds.

## Proposed syntax

Kakoi source files use the `.koi` extension. In this example, the type of `hour` determines what happens at midnight.

```text
type Hour = int[0..23] @wrap
type Name = string[len: 1..16]

fn main() {
    let name: Name = "Saku"
    var hour: Hour = 23
    hour += 1
    print(name, hour)  // Saku 0
}
```

`Hour` wraps from 23 to 0. `Name` accepts strings of 1 to 16 Unicode scalar values. The goal is to catch constraint violations at compile time wherever possible and require explicit checks when validity depends on runtime input.

## Language support

English is the default language for the project. Japanese documentation and compiler diagnostics are planned.
