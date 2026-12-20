# Kakoi language specification

**Draft 0.1** · [Project README](../README.md) · [Japanese README](../README.ja.md)

A Kakoi type describes a set of admissible values. It can also specify how to handle a result that falls outside that set. The distinction matters even for a clock.

```text
type Hour = int[0..23] @wrap

let midnight = Hour(24)      // 0
let valid = 24 in Hour       // false
let count = Hour.size        // 24
```

Construction applies the type's boundary policy. Membership examines the original value. Counting considers each valid value once.

This is a design draft. The **core** is the initial implementation target. The [extensions](#extensions) describe later proposals. The examples describe expected behavior for a future compiler. In this document, *must* marks a requirement and *may* permits a choice. Examples are independent unless the text says otherwise.

The source conventions, exact integer arithmetic, rules for composite sampling and restrictions on transition families are working choices for this draft. The [open questions](#open-questions) identify decisions that still affect portability or safety.

## Contents

- [Source and execution](#source-and-execution)
- [Types and values](#types-and-values)
- [Constraints](#constraints)
- [Static checking](#static-checking)
- [Boundary behavior](#boundary-behavior)
- [Sets and sampling](#sets-and-sampling)
- [Extensions](#extensions)
- [Diagnostics and test cases](#diagnostics-and-test-cases)
- [Open questions](#open-questions)

## Source and execution

**Core.** Kakoi source files use UTF-8 and the `.koi` extension. An executable program has one entry point, `fn main()`, with no parameters and a `void` result. Examples may show a declaration or a fragment of a function body on its own.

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

Identifiers are case-sensitive. The core accepts an ASCII letter or underscore followed by ASCII letters, digits or underscores. A line comment starts with `//` outside a literal. A newline ends a complete statement. A closing brace can also end its last statement. A list inside delimiters or an expression after an infix operator may span lines.

Integer literals use decimal digits. A decimal point between digits forms a floating-point literal. In `1..6`, the two dots form a range delimiter. A character literal uses single quotes and contains one Unicode scalar value. String literals use double quotes. Both support escaped quotes, an escaped backslash, `\n`, `\r`, `\t` and `\u{hex}` for a Unicode scalar value.

The proposed command-line names are `kakoi` for the driver and `kakoic` for the compiler. The intended driver commands are `run`, `build`, `check`, `fmt` and `test`. Command-line behavior is outside the language rules in this draft.

### Reading the syntax

This grammar outlines the forms used in the draft. Quoted text represents tokens. Braces denote repetition, brackets denote optional parts and a vertical bar separates alternatives. Line separators are implicit. The type expressions below use separate rules for unions and intersections to show their precedence. The grammar leaves expressions (`expr`), calls, attribute arguments and constraint contents to the rules and examples that follow.

```ebnf
program     = { declaration }
declaration = "type" name "=" typeSpec | function
function    = "fn" name "(" [ parameters ] ")" [ "->" typeExpr ] block
parameters  = parameter { "," parameter }
parameter   = name ":" typeExpr
block       = "{" { statement } "}"
statement   = binding | assignment | call | "return" [ expr ]
            | "if" expr block [ "else" block ]
            | "for" name "in" typeExpr block
binding     = ( "let" | "var" ) name [ ":" typeExpr ] "=" expr
assignment  = name ( "=" | "+=" | "-=" ) expr
typeSpec    = typeExpr [ "where" predicate ] [ policy ] { attribute }
typeExpr    = setTerm { "|" setTerm }
setTerm     = typeAtom { ( "&" | difference ) typeAtom }
typeAtom    = name [ constraint ] | "(" typeExpr ")"
            | "array" "<" typeExpr ">" [ constraint ]
            | "struct" "{" fields "}" | "enum" "{" variants "}"
fields      = { name ":" typeExpr }
variants    = variant { [ "," ] variant }
variant     = name [ "@weight" "(" integer ")" ]
predicate   = expr | "{" expr "}"
policy      = "@" builtIn | "{" { boundary "=>" action } "}"
boundary    = "underflow" | "overflow"
action      = builtIn | expr
builtIn     = "strict" | "clamp" | "wrap" | "bounce" | "random"
            | "respawn" "(" constant ")"
```

The token `difference` is a single backslash (`\`). Record fields occupy separate lines. Enum variants are separated by commas or line breaks. `name` includes built-in type names in type positions. A `constraint` is a range, a list of alternatives or a list of named conditions. The [extensions](#extensions) add lifetime attributes, the `die` and `evolve` actions, and `odds` expressions.

- `let` binds an immutable value. `var` permits reassignment within the declared type. Both require an initializer. A block introduces a lexical scope.
- Function arguments are evaluated once, from left to right. A function without an explicit result type returns `void`. Every reachable path in a value-returning function must return a value of the declared type.
- `if` takes a `bool` and executes only the selected branch. `for x in T` uses the enumeration rules for `T`.
- `print` writes its arguments in order, separated by one space, followed by a newline. The quotes around a string literal are absent from the output.

Parentheses group expressions. In decreasing order of precedence, the remaining forms are calls, field access and indexing (all at the same level), prefix operators (`-`, `!`, `?`), multiplicative operators (`* / %`), additive operators (`+ -`), comparisons (`== != < <= > >=`) and `in`, `&&`, then `||`. Arithmetic at the same precedence associates to the left. Comparisons do not chain. Operands evaluate left to right. Boolean conjunction and disjunction short-circuit.

## Types and values

**Core.** A constraint narrows the values of a base type. Constraints on the same declaration must all hold. A policy changes what happens at a write or conversion. It never enlarges the set of valid stored values.

| Type | Values |
| --- | --- |
| `int` | Arbitrary-precision integers |
| `i8`, `i16`, `i32`, `i64` | Signed integers with the indicated bit width |
| `u8`, `u16`, `u32`, `u64` | Unsigned integers with the indicated bit width |
| `float` | Binary64 floating-point values |
| `rational` | Exact ratios of integers with a nonzero denominator |
| `bool` | `true` and `false` |
| `char` | One Unicode scalar value |
| `string` | A finite sequence of Unicode scalar values |
| `array<T>` | A finite ordered sequence of values of `T` |
| `struct` | A record with a fixed set of named fields |
| `enum` | One of a declared set of distinct variants |
| `void` | Absence of a function result |

For width `N` the unsigned range is `0..(2^N - 1)` and the signed range is `-2^(N-1)..(2^(N-1) - 1)`. Here `^` denotes mathematical exponentiation. A fixed-width destination is strict by default. Integer arithmetic computes its mathematical result before the destination checks its bounds. Integer division truncates toward zero and `a % b` equals `a - (a / b) * b`. Integer division or remainder by zero is an error. A known zero divisor must be diagnosed at compile time. A zero encountered at runtime must stop the operation before any assignment takes effect.

### Named types

A `type` declaration introduces a distinct nominal type. Two declarations with identical constraints can represent different concepts.

```text
type HP = int[0..100]
type Battery = int[0..100]

let battery: Battery = 80
let wrong: HP = battery             // compile-time error
let converted = HP(battery.value)   // explicit conversion, 80
```

A fresh literal or unnamed expression can initialize a named type after its constraints have been checked. A value already carrying a different name requires explicit conversion. For ordinary named values, `.value` exposes the underlying value. `T(expr)` constructs a value of `T` using the rules for its destination. To convert between different named types, write `T(source.value)`. A constructor cannot bypass a failed check.

Arithmetic on two values of the same named integer type, or on one such value and a plain integer, produces an unnamed integer result. Combining two different named types in arithmetic requires an explicit conversion. Without an annotation, a binding keeps the initializer's type. For `var n = 0` the type is `int`. The current value being zero does not limit future writes to zero.

## Constraints

### Ranges and alternatives

**Core.** A square bracket includes its endpoint. A parenthesis excludes it. An omitted endpoint leaves that side unbounded within the base type. A range is a set, so duplicate alternatives count once.

```text
type Age = int[0..150]
type Port = int[1..65535]
type Index = int[0..10)
type Positive = int[1..]
type NonPositive = int[..0]
type Odd = int[1..100 step 2]
type ValidID = int[1..100 | 200..300]
type Probability = float[0.0..1.0]
type Enabled = bool[true]
type Method = string["GET" | "POST" | "DELETE"]
```

A range `(a..b]` excludes `a` and includes `b`. An empty interval admits no values. Inside one pair of brackets, `|` separates alternatives. For example, `ValidID` excludes every value from 101 through 199. A point such as `true` denotes a singleton. Range bounds must be constants of a compatible base type. Integer `step` requires a positive, constant integer and a finite included lower endpoint. In the example, `Odd` contains 1, 3, …, 99. A nonpositive step is a declaration error. A bounded floating-point interval excludes NaN.

### Characters and strings

```text
type Upper = char['A'..'Z']
type Lower = char['a'..'z']
type Digit = char['0'..'9']
type Alphabet = Upper | Lower
type AlphaNumeric = Alphabet | Digit

type Username = string[len: 3..16, chars: AlphaNumeric]
type PIN = string[len: 4, chars: Digit]
type SourceFile = string[len: 5..255, suffix: ".koi"]
```

```text
type ShortLabel = string[len: 1..8, bytes: 1..12]
type ProductCode = string[pattern: /^[A-Z]{3}-[0-9]{4}$/]
type Initials = string[len: 2, chars: Upper, lex: "AA".."AZ"]
```

`Initials` uses `Upper` from the previous block and includes both endpoints. `ProductCode` illustrates the proposed pattern syntax.

Character ranges follow Unicode scalar order and skip surrogate code points. Strings are compared as stored, without implicit normalization or case folding.

| String constraint | Required condition |
| --- | --- |
| `len` | The number of Unicode scalar values equals a given count or lies in a given range. |
| `bytes` | The length of the UTF-8 encoding satisfies the count or range. |
| `chars` | Every scalar belongs to the specified character set. |
| `prefix`, `suffix` | The string starts or ends with the given sequence, respectively. |
| `contains` | The given sequence occurs contiguously. |
| `lex` | The string lies in a lexicographic interval under scalar order. A proper prefix sorts first. |
| `pattern` | The entire string matches a regular expression. The dialect is an open question. |

`"Saku0512"` belongs to `Username`. `"ab"` is too short and `"abc!"` contains a disallowed character. `"0007"` belongs to `PIN` and retains its leading zeros. The single character `"ハ"` has length 1 and takes 3 UTF-8 bytes. The sequence `"e\u{301}"` has length 2 even if it appears as one glyph.

### Arrays, records and enums

```text
type Lottery = array<int[1..43]>[
    len: 6,
    unique: true,
    sorted: asc
]

type Period = struct {
    start: int
    end: int
} where value.start <= value.end

type Coin = enum { Heads, Tails }
```

Array constraints apply after each element meets its element type. `len` counts elements. `unique: true` requires pairwise distinct elements. `sorted: asc` requires nondecreasing order and `sorted: desc` requires nonincreasing order. Combining uniqueness with ascending order makes the order strictly increasing. A sorting constraint validates the supplied order without rearranging it.

A record must contain each declared field exactly once. The checker validates each field before testing relationships among fields. Thus `{ start: 4, end: 4 }` belongs to `Period` and `{ start: 5, end: 4 }` fails. An enum value names one declared variant, for example `Coin.Heads`.

### Predicate refinements

A `where` clause can further restrict any value type. Within it, `value` denotes the candidate after the base constraints have passed. The predicate must return `bool` and must be pure and terminating. It cannot sample, read a clock, mutate state or perform I/O.

```text
type Even = int where value % 2 == 0

type Identifier = string[len: 3..16, chars: AlphaNumeric] where {
    value[0] in Alphabet
}
```

Here `Alphabet` and `AlphaNumeric` come from [Characters and strings](#characters-and-strings). Indexing is zero-based. A string index selects one scalar value. An out-of-bounds index is an error. The length check guarantees that the first character exists before the predicate runs. `"A12"` qualifies and `"1AB"` fails. If a predicate cannot be evaluated safely, the implementation must report the failure. It may never assume the predicate held.

## Static checking

**Core.** The checker must preserve each stored value's declared type. It checks nominal compatibility first, then the possible values of the expression. At a strict destination, the following rules apply.

| What the checker can establish | Required behavior |
| --- | --- |
| Every possible value satisfies the destination. | Accept the write. |
| No possible value satisfies the destination. | Reject the write as a constraint violation. |
| The possible values overlap only partly, or the checker lacks proof. | Require an explicit check before the write. |

A type annotation is a requirement, never evidence that an input is valid. An implementation must not guess that a runtime value will pass. A non-strict policy can handle the cases it explicitly covers, as described in [Boundary behavior](#boundary-behavior).

### Range inference

The checker computes a conservative set of possible results. Every actual result must belong to that set. For finite integer intervals `[a..b]` and `[c..d]`, addition yields `[a+c..b+d]`, subtraction yields `[a-d..b-c]` and multiplication takes the minimum and maximum of `a*c`, `a*d`, `b*c` and `b*d`.

```text
fn calculate(a: int[1..10], b: int[5..20]) {
    let sum = a + b          // int[6..30]
    let difference = a - b   // int[-19..5]
    let product = a * b      // int[5..200]
}
```

An interval can contain unreachable values. For example, the endpoints of `int[1..9 step 2]` also enclose 2. A checker that has lost the step information must still verify the oddness constraint before assigning to that type.

### Membership and narrowing

`x in T` checks all of `T`'s value constraints without invoking a policy or changing `x`. It produces a `bool`. The true branch gains proof of membership for the tested value. A comparison with a constant can also narrow an interval.

```text
type Port = int[1..65535]

fn showPort(raw: int) {
    if raw in Port {
        let port: Port = raw
        print(port)
    } else {
        print("Invalid port")
    }
}
```

The binding would fail to type-check outside the guard. A check on one evaluation of an expression does not validate a second evaluation. Bind the result once and check that binding. Reassignment invalidates facts about the previous value. After branches merge, the checker may rely only on facts true on every incoming path.

The same rule covers runtime predicates. A successful `raw in T` proves the predicate for that unchanged candidate even when static analysis could not derive it. Membership never removes a different nominal type. Use `.value` when an explicit change of type is intended.

## Boundary behavior

**Core.** A policy belongs to the destination. It applies when initializing or assigning a binding, passing an argument to a typed parameter, returning a value to a declared result type, constructing a typed element or field, or calling `T(expr)`. A bare arithmetic expression has no destination policy.

```text
type HP = int[0..100] @clamp

var a: HP = 90
a = a + 20 - 20   // one write, 90

var b: HP = 90
b += 20           // first write, 100
b -= 20           // second write, 80
```

A compound assignment reads the current value once, computes the result and performs one write. For each write the implementation must follow these steps.

1. Evaluate the candidate once and check type compatibility.
2. If the candidate meets every constraint, store it unchanged.
3. Otherwise select the applicable policy. For an ordered range, `underflow` means below the lower endpoint and `overflow` means above the upper endpoint. Equality with an excluded endpoint also triggers the action on that side. An omitted side is strict.
4. Apply the action once. Validate its output against all destination constraints before committing the write. A failed action leaves the old binding unchanged. The [transition extension](#type-transitions) defines separate rules for changing variants.

For an invalid candidate within a gap or one that fails only a predicate, neither directional action applies. Such cases use strict checking unless a whole-type action explicitly handles them. A directional action requires an ordered domain with the corresponding bound. A string length constraint alone supplies no rule for padding or truncation.

### Built-in actions

| Action | Meaning | Example |
| --- | --- | --- |
| `@strict` | Require proof of membership. This is the default. | `int[1..6]` rejects 7. |
| `@clamp` | Choose the exceeded endpoint of a closed bounded numeric interval. | 105 in the context of `[0..100]` becomes 100. |
| `@wrap` | Cycle through a contiguous, closed integer interval. | 24 in the context of `[0..23]` becomes 0. |
| `@bounce` | Reflect at each endpoint of a contiguous, closed integer interval. | 13 in the context of `[0..10]` becomes 7. |
| `@respawn(c)` | Replace an invalid candidate with a valid constant `c`. | `@respawn(50)` resets an invalid score to 50. |
| `@random` | Draw one valid replacement using the destination's sampling rules. | For a six-sided die, every replacement belongs to `[1..6]`. |

The short form applies to both directions. `@clamp`, `@wrap` and `@bounce` require nonempty intervals without gaps or additional predicates. A singleton qualifies. Whole-type `@respawn(c)` and `@random` can also handle failures of other value constraints. The checker must reject incompatible policies, invalid reset constants and declarations that specify the same direction twice. A policy cannot repair a base-type mismatch. If a candidate might fail on a strict side, the program must guard that side even when the opposite side has an action.

For an integer candidate `x` and inclusive endpoints `L` and `U`, let `mod(a, n)` denote the unique remainder in `[0..n-1]` for positive `n`. This definition works for negative inputs as well.

- **Wrap** computes `L + mod(x - L, U - L + 1)`.
- **Bounce** uses `d = U - L`. If `d = 0`, return `L`. Otherwise set `r = mod(x - L, 2*d)` and return `L + min(r, 2*d - r)`.

Reflection carries no hidden velocity. For `[0..10]`, both −3 and 23 reflect to 3. For a singleton interval, wrapping and reflection always return its only value.

### Independent directions

```text
type PlayerHP = int[1..100] {
    underflow => respawn(100)
    overflow => clamp
}

var hp: PlayerHP = 95
hp += 10    // 100
hp -= 120   // -20 triggers a reset to 100
```

The lower bound is deliberately 1. With a lower bound of 0, a result of exactly 0 would be valid and would never trigger `underflow`.

### Custom actions

A directional action can be a pure expression. Here `value` denotes the original out-of-range result.

```text
type Money = int[0..10000] {
    underflow => 0
    overflow => value / 2
}

let saved = Money(15000)     // 7500
let invalid = Money(30000)   // compile-time error, 15000 is still too large
```

An implementation must reject a statically known failure. If an explicit action computes an invalid result at runtime, the write fails with a diagnostic. Reapplying the same action recursively would change the program's meaning.

## Sets and sampling

### Set operations

**Core.** Set operations compare underlying values from compatible domains. They do not implicitly convert one named variable to another. The new declaration has its own name and strict policy unless it declares a policy of its own.

```text
type A = int[1..10]
type B = int[5..15]

type Either = A | B    // 1..15
type Both = A & B      // 5..10
type OnlyA = A \ B     // 1..4

let count = Either.size     // 15
let smallest = Both.min     // 5
let largest = OnlyA.max     // 4
```

Intersection (`&`) and difference (`\`) bind more tightly than union (`|`). Equal-precedence operators associate to the left. Parentheses override grouping. The set of a type is independent of its boundary policy.

| Operation | Requirement |
| --- | --- |
| `x in T` | Membership is decidable for this value. |
| `T.min` and `T.max` | The domain has the requested attainable extremum and the implementation can determine it. |
| `T.size` | The implementation can compute an exact finite cardinality. |
| `for x in T` | The implementation can enumerate every distinct value exactly once. |
| `?T` | The implementation can sample the specified distribution over a nonempty finite domain. |

A constraint may be easy to check on one input while counting or generating all valid inputs is infeasible. Unsupported operations require a diagnostic. In particular, `?int` has no uniform distribution over all integers. An empty set has size zero, yields zero iterations and cannot be sampled.

Enumeration uses ascending order for integer and character sets, declaration order for enums, and increasing length followed by scalar order for strings. Other enumeration orders remain open. A program must not depend on an unspecified order.

```text
type SmallOdd = int[1..5 step 2]

for n in SmallOdd {
    print(n)    // 1, 3 and 5 on separate lines
}
```

### Drawing values

```text
type Dice = int[1..6]
type Digit = char['0'..'9']
type PIN = string[len: 4, chars: Digit]

let face = ?Dice         // one Dice
let rolls = 3?Dice       // three independent draws, in order
let bit = ?bool          // false or true
let pin = ?PIN           // one of 10000 strings, including "0000"
```

Each evaluation of `?T` makes a fresh draw. Reusing a binding reuses the result. `n?T` with a nonnegative integer literal `n` produces an array of length `n`, sampling with replacement. By default, each distinct admissible value is equally likely. Overlapping alternatives do not give shared values extra weight.

```text
type HamChar = char['ハ' | 'ム']
type HamWord = string[len: 2..4, chars: HamChar]

print(HamWord.size)   // 28
let word = ?HamWord
```

There are 4 words of length 2, 8 of length 3 and 16 of length 4. Each word has probability 1/28. Drawing the length uniformly first would give the wrong distribution. This rule also applies to admissible arrays and records with constraints spanning multiple elements or fields.

A record can be drawn as a single value. Using `HamWord` from the previous block, this type admits 28 × 100 × 20 × 20 = 1,120,000 distinct records.

```text
type Character = struct {
    name: HamWord
    hp: int[1..100]
    attack: int[1..20]
    defense: int[1..20]
}

let player = ?Character
```

### Weighted enums

```text
type Rarity = enum {
    Normal    @weight(70)
    Rare      @weight(25)
    Legendary @weight(5)
}
```

A weight is a positive integer constant. An omitted weight is 1. The probability of a variant is its weight divided by the sum of all variant weights. `Rarity.size` is 3 and `?Rarity` yields `Rarity.Legendary` with probability 1/20. Weights affect direct enum sampling. They do not multiply the number of elements in a set.

## Extensions

These features extend the core. Each proposal specifies observable behavior while leaving implementation strategy open.

### Exact probability

`odds { ... }` returns a `rational`. The last expression in the block must be a `bool`. Each possible outcome contributes its probability exactly once when that expression is true. For independent draws, multiply their individual probabilities along each path and sum the weights of successful paths.

```text
type Dice = int[1..6]

let two = odds { ?Dice + ?Dice == 7 }   // 6/36 = 1/6
let one = odds { ?int[2..12] == 7 }     // 1/11
let reused = odds {
    let x = ?Dice
    x + x == 7
}                                       // 0
```

Each comparison uses a quantity with minimum 2 and maximum 12. The third quantity takes only even values. In the [word example](#drawing-values), `odds { ?HamWord == "ハムハム" }` is 1/28.

An `odds` block must have a finite, terminating evaluation with known probabilities. It may bind local constants and make modeled draws. It must not perform I/O, read a clock, mutate external state or consume live random draws. The compiler must give an exact result or report why exact evaluation is unavailable. A simulation cannot silently replace the calculation.

### Value lifetimes

```text
type HeartRate = int[30..250] @expires(3s)
type Ticket = string @uses(1)
type Counter = int[0..100] @writes(3)

let ticket: Ticket = "A12"
print(ticket)   // A12
print(ticket)   // error, the single permitted read has been consumed
```

| Attribute | Proposed behavior |
| --- | --- |
| `@expires(d)` | A positive duration starts at construction. A read or write at or after the deadline fails. |
| `@uses(n)` | Permit `n` successful reads. The next read fails. |
| `@writes(n)` | Permit `n` successful writes after initialization. This does not make a `let` binding mutable. |
| `@immortal` | No time or usage limit. This is the default and excludes the three limits above. |

Durations such as `3s` and `30min` use seconds and minutes. Time is measured with a monotonic clock. Counts are nonnegative integer constants. Combined limits are conjunctive. A compound assignment requires both a read and a write. A value with a remaining-use count of zero cannot be refreshed by assigning to it.

A move transfers ownership together with the original deadline and counters. The source becomes unavailable. Copying a restricted value, extracting `.value` or converting it to an unrestricted type must never silently reset or discard its limits. The same rule applies inside an aggregate. A checker must reject a provable use after a move or exhaustion. The ticket example therefore fails to compile at the second call. Its comments describe the individual reads. An expiration that depends on elapsed time requires a runtime check.

The proposed boundary action `die` ends the lifetime of its destination. A later access must fail. The design still needs rules for borrowing and for paths where only some branches invalidate a binding.

### Type transitions

`evolve(T)` forwards the candidate to a different member of a declared family. A union of types linked by `evolve` forms a tagged family. This extension allows a declared member such as `Egg` to initialize a family binding directly. The stored tag records the active variant. Unions without transitions retain the core set semantics.

```text
type Egg = int[0..9] {
    overflow => evolve(Chicken)
}

type Chicken = int[10..99] {
    underflow => evolve(Egg)
    overflow => evolve(Phoenix)
}

type Phoenix = int[100..999] {
    underflow => evolve(Chicken)
    overflow => clamp
}

type Pet = Egg | Chicken | Phoenix

var pet: Pet = Egg(0)
pet += 15
print(typeof(pet))  // Chicken
pet += 100
print(typeof(pet))  // Phoenix
pet -= 110
print(typeof(pet))  // Egg
```

The binding's static type remains `Pet`. Here `typeof` observes the active variant. Each transition preserves the pending numeric result. The final update takes 115 to 5, so the route goes through `Chicken` before reaching `Egg`. There is only one committed write.

For this proposal, variants must have disjoint integer ranges. Every transition target must belong to the declared family. If the same variant is visited twice for the same candidate, the transition fails without committing a partial result. A value stored in a binding of type `Egg` alone cannot silently become a `Chicken`.

## Diagnostics and test cases

English is the default language for diagnostics. Japanese messages are planned. Changing the diagnostic language must leave the program's meaning unchanged. A diagnostic for a failed check should identify the source location, the expected constraint, the actual value or inferred range, and the reason the program was rejected.

```text
fn display(x: int[1..100]) {
    let small: int[0..50] = x
}
```

One possible diagnostic follows. The wording is illustrative.

```text
example.koi:2:29  Cannot prove that x satisfies int[0..50].
    let small: int[0..50] = x
                            ^
    Inferred range      int[1..100]
    Possible violations 51..100
    Check x <= 50 before assigning it to small.
```

The cases below are expected results for future implementations. Type names refer to the declarations in the corresponding sections. Each row starts with fresh bindings.

| Rule | Input | Expected result |
| --- | --- | --- |
| Membership | `24 in Hour` | `false`, with no wrapping |
| Constructor | `Hour(-1)` | 23 |
| Multiple wraps | `Hour(49)` | 1 |
| Reflection | 23 with `@bounce` on `[0..10]` | 3 |
| Singleton | −8 with `@bounce` on `[7..7]` | 7 |
| Open endpoint | `10 in Index` | `false` |
| Noncontiguous range | `150 in ValidID` | `false` |
| Nominal identity | Assign a `Battery` variable directly to `HP` | Compile-time error even if both ranges match |
| Narrowing | Assign `x: int[1..100]` to `int[0..50]` inside `if x <= 50` | Accepted |
| Strict write | Assign `70000` to `Port` | Compile-time error |
| One write | Starting at 90 with `@clamp` on `[0..100]`, assign `90 + 20 - 20` | 90 |
| Two writes | Starting at 90 with `@clamp` on `[0..100]`, apply `+= 20` then `-= 20` | 80 |
| Reset | `PlayerHP(0)` | 100 |
| Custom action | `Money(30000)` | Rejected after one action |
| Unicode lengths | `"ハ" in string[len: 1, bytes: 3]` | `true` |
| Record invariant | `{ start: 5, end: 4 } in Period` | `false` |
| Array uniqueness | `[1, 5, 5, 18, 30, 42] in Lottery` | `false` |
| Set cardinality | `Either.size` | 15 |
| Set difference | `OnlyA.max` | 4 |
| Stepped range | `Odd.size` | 50 |
| String cardinality | `HamWord.size` | 28 |
| Weighted draw | Probability of `Rarity.Legendary` | 1/20 |
| Unsupported sampling | `?int` | Diagnostic |
| Exact probability extension | Draw two dice independently and sum to 7 | 1/6 |
| Lifetime extension | Read `HeartRate` exactly 3 seconds after construction | Expired |
| Transition extension | Start at `Phoenix(115)` in `Pet` and subtract 110 | `Egg(5)` |

## Open questions

- Which proof rules beyond constant evaluation, interval arithmetic and guarded membership should every checker support? Which predicate functions can the compiler certify as pure and terminating?
- Which regular expression dialect, non-finite floating-point behavior and enumeration orders for composite types should be portable?
- How should an implementation expose resource limits for exact counting, sampling and probability calculations?
- How should a program recover from a failed custom action, an expired value or a failed transition? What ownership and borrowing rules preserve the guarantees across function calls?
