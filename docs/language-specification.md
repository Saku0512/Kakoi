# Kakoi language specification v0.4.0

**Official specification** · 2026-12-21 · [Project README](../README.md) · [Japanese README](../README.ja.md)

A Kakoi type describes a set of admissible values. It can also specify how to handle a result that falls outside that set. The distinction matters even for a clock.

```text
type Hour is int[0..23] => wrap;

let midnight: Hour = Hour(24);  // 0
let valid: bool = 24 in Hour;   // false
let count: int = Hour::size;    // 24
```

Construction applies the type's boundary policy. Membership examines the original value. Counting considers each valid value once.

This edition fixes the language rules for v0.4.0. It adds pinned project manifests, path-derived modules, explicit imports and default-private declarations while retaining v0.3.0 source as a compatible subset. A conforming implementation supports the **core**. Each [extension](#extensions) is optional. Its rules apply whenever it is enabled. The [compiler roadmap](../ROADMAP.md) tracks implementation milestones separately. The [Coq verification record](type-safety.md) states which properties have been proved.

The rules in this edition govern conformance. A change to the grammar, required verdicts or observable behavior requires a new specification version. In this document, *must* marks a requirement and *may* permits a choice. Examples are independent unless the text says otherwise.

The [conformance rules](#conformance-and-limits) distinguish required diagnostics from implementation limits. In a block containing negative examples, check each marked error separately with its prerequisites. Successful results describe the corresponding program with erroneous statements omitted. A rejected program never starts execution.

**Migrating from Draft 0.2.** Type and family declarations now use `is` between the name and definition; `=` remains the value-assignment operator. The [reference analysis](#reference-facts) fixes the evidence used for acceptance. Code that relied on a more powerful solver may need an explicit membership guard. A rejected check has a [primary diagnostic](#primary-diagnostic). A check interrupted by a resource limit is [incomplete](#completed-and-incomplete-checks). Optimizations must preserve both static decisions and observable effects.

## Contents

- [Source and execution](#source-and-execution)
- [Projects and modules](#projects-and-modules)
- [Syntax and keywords](#syntax-and-keywords)
  - [Terminators and blocks](#terminators-and-blocks)
  - [Programs and expressions](#programs-and-expressions)
  - [Types and constraints](#types-and-constraints)
- [Types and values](#types-and-values)
- [Operator typing rules](#operator-typing-rules)
- [Expression evaluation](#expression-evaluation)
- [Constraints](#constraints)
- [Static checking](#static-checking)
  - [Minimum static checks](#minimum-static-checks)
  - [Reference facts](#reference-facts)
  - [Range inference](#range-inference)
  - [Control flow and calls](#control-flow-and-calls)
  - [Acceptance and missing evidence](#acceptance-and-missing-evidence)
- [Boundary behavior](#boundary-behavior)
- [Sets and sampling](#sets-and-sampling)
  - [Domain evidence](#domain-evidence)
- [Extensions](#extensions)
  - [Binding states](#binding-states)
  - [Value ownership](#value-ownership)
  - [Operation permissions](#operation-permissions)
- [Diagnostics and test cases](#diagnostics-and-test-cases)
  - [Primary diagnostic](#primary-diagnostic)
  - [Decision cases](#decision-cases)
  - [Syntax conformance cases](#syntax-conformance-cases)
- [Conformance and limits](#conformance-and-limits)
  - [Completed and incomplete checks](#completed-and-incomplete-checks)
  - [Optimization and observable behavior](#optimization-and-observable-behavior)

## Source and execution

**Core.** Kakoi source files use UTF-8 and the `.koi` extension. An executable program has one entry point, `fn main()`, with no parameters and a `void` result. Examples may show a declaration or a fragment of a function body on its own.

One file forms one module. Register declarations, check the entire module, then call the entry point once. A declaration fragment can be checked without an entry point. Execution is single-threaded. Normal return from the entry point ends the program.

```text
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    let mut hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
```

Identifiers are case-sensitive. The core accepts an ASCII letter or underscore followed by ASCII letters, digits or underscores. Outside literals, `//` starts a comment through the end of the line and `/*` opens a block comment ending at the first `*/`. Block comments do not nest. Reject an unterminated block comment. The [pattern scanning rule](#lexical-rules) takes precedence when a pattern is expected. Line breaks and indentation never terminate a statement.

Integer literals use decimal digits. A decimal point between digits forms a floating-point literal. In `1..6`, the two dots form a range delimiter. A character literal uses single quotes and contains one Unicode scalar value. String literals use double quotes. Both support escaped quotes, an escaped backslash, `\n`, `\r`, `\t` and `\u{hex}` for a Unicode scalar value.

Use ASCII digits for numbers. Outside literals and comments accept space and tab as horizontal whitespace. Reject invalid UTF-8, unescaped delimiters inside a literal, unknown escapes and a decoded character literal of any length other than one scalar. The only escapes in quoted literals are the two escaped quotes, the escaped backslash and the four forms listed above.

The [compiler reference](compiler.md) defines the `kakoi` project and single-file command-line behavior. Command-line behavior is outside the normative language core.

## Projects and modules

A project is rooted by `Kakoi.toml`. Its `[package]` table contains a strict
lowercase package `name`, a complete SemVer `version`, and
`edition = "0.4.0"`. The compiler never selects a newer language edition
implicitly. Local dependencies have the form `name = { path = "../name" }`;
the key must equal the dependent package name.

Each UTF-8 `.koi` file is one module. `src/lib.koi` is the package root,
`src/reservation.koi` is `package::reservation`, and nested directories add
path components. Executable roots are `src/main.koi` and
`src/bin/name.koi`; they are not importable library modules. Only modules
reachable through explicit imports from a selected root participate in a
compilation.

Top-level declarations and struct fields are private to their defining module
unless marked `pub`. A public enum type exports all of its variants. A public
function signature or public field must not expose a private named type. A
record with any private field cannot be constructed outside its defining
module; public fields remain subject to the complete record invariant on every
write.

Imports precede all ordinary declarations and name one declaration or module:

```text
use booking::reservation::Reservation;
use booking::reservation as reservation;
```

`as` introduces a local alias. Edition 0.4.0 has no wildcard import, grouped
import, re-export, or implicit transitive dependency access. Cross-file access
always requires `use`, including within one package. The words `pub`, `use`,
`as`, and `test` are contextual, so they remain valid identifiers outside
their special positions.

Every executable root contains exactly one private, parameterless, void
`fn main()`. A library or ordinary module must not declare an entry point, and
loading a module performs no executable initialization. Nominal type identity
comes from the canonical package, module, and declaration—not an import alias.

A test declaration has the form `test fn name() { ... }`. It is private,
parameterless, returns `void`, cannot be called directly, and is excluded from
production binaries. Inside a test declaration only, `assert(condition)` and
`assert_eq(actual, expected)` are built-in actions; each also accepts a final
string-literal message. A failed assertion stops that test without stopping
the remaining suite. The project test workflow defines discovery and execution
order separately.

Project command and manifest errors precede dependency-manifest and package
cycle errors. After those prerequisites succeed, apply the existing seven
source-diagnostic phases across all reachable modules. Compare phase first,
then root package before dependencies, dependency package name, module path,
source span, and the existing code order. Missing, private, ambiguous, and
duplicate imports identify the import span; a cycle identifies its import or
manifest edge. JSON diagnostics add `package`, `module`, and
`cross_file_related` without changing schema version 1.

### Migration from edition 0.3.0

Single-file commands interpret existing source as edition 0.4.0 and preserve
the v0.3.0 behavior. To move that source into a project, add `Kakoi.toml`, put
the executable in `src/main.koi`, add `pub` only to declarations forming the
external API, and add explicit `use` declarations for every cross-file name.
Manifests that omit `edition` or select `"0.3.0"` are rejected rather than
silently upgraded.

## Syntax and keywords

Identifiers follow the spelling rules in [Source and execution](#source-and-execution). The following lowercase spellings are reserved in all identifier positions.

```text
type family is fn let mut var if else for in return where struct enum array
true false odds base typeof
int i8 i16 i32 i64 u8 u16 u32 u64 float rational bool char string void
```

Other words are contextual. In particular, `step` introduces a stride inside a range, `clamp` names a built-in action in a policy, and `value` denotes the candidate inside a predicate or action. Outside those contexts, `let clamp: int = 1;` and `let value: int = 2;` are valid. A field called `value` is always selected with `.`, even in `value.value`. The implicit candidate shadows any surrounding binding of that name. In action position a complete built-in action takes precedence over a same-spelled expression. For `respawn`, follow [reset constant resolution](#reset-constants). Parenthesizing the whole action forces expression parsing.

### Lexical rules

The EBNF uses quoted tokens, grouping `( )`, optional parts `[ ]`, repetition `{ }` and alternatives `|`. Uppercase symbols are lexical tokens. Match the longest token subject to the decimal-point rule and the array delimiter rule below. Apply the contextual choices for [predicates and actions](#types-and-constraints) as part of the grammar. The grammar includes extension syntax. Core-only implementations must diagnose use of an unsupported extension.

| Token | Definition |
| --- | --- |
| `ID` | A case-sensitive identifier other than a reserved word. Contextual words match `ID` outside their special position. |
| `INT`, `FLOAT` | One or more decimal digits, or two such sequences separated by a single dot, respectively. A leading sign is a separate token. |
| `CHAR`, `STRING` | The quoted literals defined above. Line breaks must be escaped. A Unicode escape has one to six hexadecimal digits and must denote a scalar value. |
| `REGEX` | In a string constraint expecting a pattern after `pattern` and `:`, scan from `/` through the next unescaped `/` on that line, before recognizing either comment opener. Pass the original interior to the [pattern parser](#pattern-syntax). |
| `DIFF` | One backslash (`\`) outside a literal. |

Treat spaces, tabs, LF, CRLF and comments as separators between tokens. Separators cannot split a token. A draw count must immediately precede `?`, as in `3?Dice`. A duration count must immediately precede its unit, as in `30s`. In a pattern position, the first slash after optional whitespace starts the pattern, even if followed by `/` or `*`. A comment may precede the `pattern` key but cannot intervene between its colon and the opening slash.

Scan `=>` as one token for a boundary action and `->` as one token for a function result. Neither is an expression operator. Kakoi v0.4.0 has no lambda syntax. When a complete array element type is awaiting its closing delimiter, consume exactly one `>` and resume longest-match scanning at the next character. Thus `array<int>=[1]` contains a closer followed by assignment, and `array<int>=> strict` contains a closer followed by a policy arrow. Elsewhere `>=` remains a comparison.

### Terminators and blocks

| Construct | Required punctuation |
| --- | --- |
| `type` and `family` declarations | One final `;` after the entire declaration, including any policy block and attributes. |
| Binding, assignment, call statement or return | One final `;`, including before `}` or end of file. A bare return is `return;`. |
| Function, `if` chain or `for` loop | A braced body with no trailing `;`. Conditions and loop headers require parentheses. |
| Struct fields and policy branches | End each with `;`, including the last. |
| Enum variants | Separate with commas. A single trailing comma is optional. |
| Braced predicate or final expression in `odds` | A single result expression with no trailing `;`. Each preceding `let` in `odds` ends with `;`. |

There is no automatic semicolon insertion and no empty statement. A newline after `return` can precede its operand. A closing brace in an initializer, predicate or policy never consumes the terminator of its enclosing statement or declaration. In `let p: rational = odds { true };`, the semicolon belongs to the binding. In `print(odds { true });` it belongs to the call. A value-returning function uses `return expr;`. It has no implicit tail expression.

```text
let row: array<int>=[1];
let grid: array<array<int>>=[[1]];
let ok: bool = grid[0][0]>=1;   // true
```

### Programs and expressions

```ebnf
program     = { useDecl } { declaration }
useDecl     = "use" path [ "as" ID ] ";"
path        = ID { "::" ID }
declaration = [ "pub" ] ( "type" ID "is" typeSpec ";" | familyDecl | function )
            | testFunction
familyDecl  = "family" ID "is" ID "|" ID { "|" ID }
              [ "where" predicate ] { attribute } ";"
function    = "fn" ID "(" [ parameters ] ")" [ "->" typeExpr ] block
testFunction = "test" "fn" ID "(" ")" block
parameters  = field { "," field }
field       = ID ":" typeExpr
structField = [ "pub" ] field
block       = "{" { statement } "}"
statement   = ( binding | assignment | call | "return" [ expr ] ) ";"
            | conditional | "for" "(" ID "in" typeExpr ")" block
conditional = "if" "(" expr ")" block [ "else" ( block | conditional ) ]
binding     = "let" [ "mut" ] ID ":" typeExpr "=" expr
assignment  = ID ( "=" | "+=" | "-=" ) expr
expr        = andExpr { "||" andExpr }
andExpr     = comparison { "&&" comparison }
comparison  = sum [ compareOp sum | "in" typeExpr ]
compareOp   = "==" | "!=" | "<" | "<=" | ">" | ">="
sum         = product { ( "+" | "-" ) product }
product     = unary { ( "*" | "/" | "%" ) unary }
unary       = ( "-" | "!" ) unary | postfix
postfix     = primary { selector } | draw
selector    = "." ID | "[" expr "]"
primary     = literal | call | ID | primitive "::" meta | ID "::" meta
            | "(" expr ")" | arrayValue | recordValue | oddsExpr
literal     = INT | FLOAT | CHAR | STRING | "true" | "false"
call        = ( ID | primitive | "base" | "typeof" ) "(" [ arguments ] ")"
arguments   = expr { "," expr }
arrayValue  = "[" [ arguments ] "]"
recordValue = "{" [ entry { "," entry } ] "}"
entry       = ID ":" expr
draw        = [ INT ] "?" typeAtom
oddsExpr    = "odds" "{" { oddsBinding ";" } expr "}"
oddsBinding = "let" ID ":" typeExpr "=" expr
meta        = "min" | "max" | "size"
```

A draw consumes one type atom. In a type position, brackets introduce a constraint. After a primary expression, square brackets select an index and a dot selects a field or variant. A draw is a complete postfix expression on its own. Parenthesize the **whole draw** before selecting a field or index. Thus `?T[0]` draws from the refinement `T[0]`, `(?T)[0]` indexes a draw, and `(?array<int[7]>[len: 1])[0]` selects the only element of a drawn array. Reject malformed constraints without retrying them as selectors. The same rule applies to counted draws. In `?rational[1/2]` the fraction is a constant. In `(?Row)[1/2]` the index uses integer division.

In expression position, an identifier followed by an argument list calls a declared function or constructs a type, as determined by name lookup. A statement consisting solely of a call discards its result. A qualified type operation such as `Dice::size` takes precedence over a bare name. A period selects a record field or enum variant. `base(expr)` takes one argument and exposes its underlying value. `typeof(expr)` is the single-argument query in the transition extension. `void` is legal only as a complete function result type. It is never a value, type operand, constructor or metadata receiver. A constructor takes exactly one argument.

### Types and constraints

```ebnf
typeSpec    = typeExpr [ "where" predicate ] [ policy ] { attribute }
typeExpr    = setTerm { "|" setTerm }
setTerm     = typeAtom { ( "&" | DIFF ) typeAtom }
typeAtom    = ( ID | primitive ) [ constraint ] | "(" typeExpr ")"
            | "array" "<" typeExpr ">" [ constraint ]
            | "struct" "{" { structField ";" } "}"
            | "enum" "{" variant { "," variant } [ "," ] "}"
primitive   = "int" | "i8" | "i16" | "i32" | "i64"
            | "u8" | "u16" | "u32" | "u64" | "float" | "rational"
            | "bool" | "char" | "string" | "void"
variant     = ID [ "@" "weight" "(" INT ")" ]
constraint  = "[" condition { "," condition } "]"
            | "(" span ( "]" | ")" ) | "[" span ")"
            | "[" alternative { "|" alternative } "]"
alternative = constant | span
span        = ( constant ".." [ constant ] | ".." constant ) [ "step" INT ]
constant    = [ "-" ] ( INT [ "/" INT ] | FLOAT ) | CHAR | STRING | "true" | "false"
condition   = ( "len" | "bytes" ) ":" ( INT | span )
            | "chars" ":" typeExpr | "pattern" ":" REGEX
            | ( "prefix" | "suffix" | "contains" ) ":" STRING
            | "lex" ":" span | "unique" ":" ( "true" | "false" )
            | "sorted" ":" ( "asc" | "desc" )
predicate   = expr | "{" expr "}"
policy      = "=>" builtIn | "{" branch [ branch ] "}"
branch      = ( "underflow" | "overflow" ) "=>" action ";"
action      = builtIn | "evolve" "(" ID ")" | expr
builtIn     = "strict" | "clamp" | "wrap" | "bounce" | "random"
            | "respawn" "(" constant ")" | "die"
attribute   = "@" ( "immortal" | "expires" "(" INT unit ")"
            | ( "uses" | "writes" ) "(" INT ")" )
unit        = "s" | "min"
```

Use the `alternative` production for a fully closed span. Bounds, singleton alternatives and [reset constants](#reset-constants) share the `constant` production. In those positions, `/` after an integer starts a fraction and requires an unsigned integer denominator. The slash remains a separate token. Check the [destination type](#rational-constraints) before accepting a fraction.

If the next token after `where` is `{`, select the braced predicate production without retrying the expression alternative. To start an unbraced predicate with a record literal, parenthesize that literal. A braced predicate encloses one expression. A following policy block is separate. In a primary expression, `{` introduces record entries. Neither a braced predicate nor an `odds` body is a statement block. A function or control-flow body contains zero or more statements.

An ordinary type declaration may specify one short policy or one branch block. A [family](#type-transitions) and any declaration inheriting a family table use member policies instead. `=>` binds to the complete declared domain, after any `where` predicate and before attributes. Use the full direction words `underflow` and `overflow` in a block. The comparison operators `<` and `>` cannot introduce branches. The short form takes a built-in action only. Custom expressions and `evolve` require explicit branches. `@` introduces lifetime attributes or an enum variant weight.

The `action` alternatives follow the [contextual keyword rules](#syntax-and-keywords). If a bare built-in name or an unparenthesized `respawn(...)` or `evolve(...)` fills the entire branch action up to its terminating `;`, select the corresponding action production before name lookup. A nested call in a longer expression follows ordinary lookup. Reject malformed built-in arguments without retrying them as a function call. Parenthesize the entire expression to force ordinary expression parsing.

Only the tokens `s` and `min` serve as duration units. A duration joins the count and unit without whitespace. A named condition must apply to the base type. Counts must be nonnegative integers. `unique: false` imposes no uniqueness requirement. A condition name may occur only once within a single bracketed condition list. Each nested list starts a new scope for this check, including lists on different fields, on array elements and on the array itself. Each attribute name may occur only once in the attribute sequence of one type or family declaration. The [lifetime rules](#value-lifetimes) also restrict which attributes can be combined. In a nested type, consecutive `>` tokens close successive array types.

```text
type Matrix is array<array<int>[len: 2]>[len: 3];  // three rows of two integers
type BadRow is array<int>[len: 2, len: 3];         // error, duplicate len in one list
```

### Names and scope

The module registers type, family and function names before checking bodies. They share one declaration namespace. A family name denotes a type in every type position. Duplicate declarations and any module declaration named `print` are errors. Type positions and `T::member` consult type declarations only.

Function parameters, loop variables and local bindings occupy the value namespace. Parameters share the scope of the function body and a loop variable shares the scope of its body. A binding becomes visible after its initializer. Reject a second binding of the same name in one scope. A nested scope may shadow an outer name.

Parameters and loop variables are immutable. An `odds` block introduces a fresh local scope. A `return` statement exits its enclosing function, including from inside a loop. In a `void` function only a bare `return` or falling off the end is valid. A non-`void` function requires a value at every return and cannot fall through. A return in a loop suffices only if every reachable path exits the function before the end of its body. A bare type or function name cannot supply a value. Kakoi v0.4.0 has no first-class functions.

In expressions, the nearest value binding wins, followed by a module name. With `X.y`, a value binding selects a record field. In its absence an enum name selects a variant. An unresolved name, a missing field or a call to a non-callable value is an error. Lookup never retries a different namespace after finding a binding. Each record and enum requires distinct field or variant names within its own declaration.

```text
type Status is enum { ok, failed };

fn main() {
    let original: Status = Status.ok;  // enum variant
    let Status: struct { ok: int; } = { ok: 7 };
    print(Status.ok);          // 7
    print(Status::size);       // 2
}
```

### Type dependencies

Resolve all module names first. Before computing any value set, layout or comparison capability, construct a graph with one vertex per declared type, including each family. A family depends on every name in its member list. Add an edge from each declaration to every type it uses to define its values. Follow aliases, all operands of set expressions, field and element types, and named constraints such as `chars`, even under parentheses. A forward reference is valid.

Reject a self-edge or any longer cycle at compile time and identify the participating declarations. Kakoi v0.4.0 gives no fixed-point or recursive-layout interpretation to a cycle. For example, membership of 0 in `X` below would have to equal its own negation.

```text
type X is int[0..1] \ X;      // error, direct cycle
type A is int[0..1] \ B;
type B is A;                  // error, A depends on B and B depends on A
```

A target mentioned only by `evolve` is a transition edge, so it does not create a value-set dependency. This permits forward and reverse transitions between independently defined domains. Dependencies introduced by predicate evaluation, actions and helpers must also pass the [termination check](#termination-of-constraint-checks).

Include dependencies from constraints on the values they inspect, including metadata queries through helpers. For example, `type T is int where value < T::size;` is circular. Inspect the candidate's underlying shape without asking for the constrained type's own membership. An action using already determined metadata does not itself define a value set.

### Statements

- `let name: Type = expression;` binds an immutable value. `let mut name: Type = expression;` permits reassignment within the declared type. Every binding requires both an explicit declared type and an initializer. The removed `var` spelling is rejected with a migration diagnostic. A block introduces a lexical scope. The lifetime extension distinguishes [replacement from reinitialization](#binding-states).
- Function arguments are evaluated once, from left to right. A function without an explicit result type returns `void`. Every normal exit from a value-returning function must supply a value of the declared type. See [returning values](#returning-values) for ownership and read accounting.
- `if` takes a `bool` and executes only the selected branch. An `else if` tests its condition only when all preceding conditions were false. Each braced body has its own scope. `for (x in T)` uses the enumeration rules for `T`.
- `print` writes its arguments in order, separated by one space, followed by a newline. The quotes around a string literal are absent from the output. Use [exact rational output](#exact-rational-output) for rational values.

The following core program uses set difference to distinguish normal hits from critical hits and misses. A roll of 5 misses. The attack roll and the health counter have different nominal types. `base(damage)` removes the roll's outer name before subtraction. The function finalizes the result as `HP` on return.

```text
type HP is int[0..100] => clamp;
type Damage is int[5..20];
type Critical is Damage[18..20];
type Miss is Damage[5];
type Normal is Damage \ (Critical | Miss);

fn attack(hp: HP) -> HP {
    let damage: Damage = ?Damage;
    if (damage in Critical) {
        return hp - base(damage) * 2;
    } else if (damage in Normal) {
        return hp - base(damage);
    } else {
        return hp;
    }
}

fn main() {
    let mut hp: HP = 100;
    for (turn in int[1..5]) {
        hp = attack(hp);
        print(turn, hp);
    }
}
```

#### Exact rational output

After [finalizing the argument](#when-a-value-becomes-final), `print` formats each rational value in lowest terms with a positive denominator. This includes named values, rational components of aggregates and [exact probabilities](#exact-probability).

- For a zero numerator, write `0`.
- For a denominator of one, write the signed numerator alone.
- Otherwise write the signed numerator, one `/` and the denominator with no intervening spaces.

Use ASCII decimal digits with no grouping, leading zeros or leading plus sign. Place a minus sign only before a negative numerator. Never round through a floating-point representation. Formatting does not change the type or perform an extra read. The output is display text. In an ordinary source expression, `1/3` still computes integer zero.

```text
print(rational(2) / rational(4), rational(-2) / rational(6));  // 1/2 -1/3
print(rational(6) / rational(3), rational(0) / rational(7));  // 2 0
print(rational(1) / rational(-3));                             // -1/3
print(odds { ?int[1..3] == 1 });                              // 1/3 (odds extension)
```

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

Decode each decimal floating-point literal as an exact decimal rounded once to binary64, nearest with ties to even. Reject a literal that rounds to infinity. A leading minus negates the rounded value, including zero. Perform each float operation separately under the same rounding rule, with gradual underflow and IEEE 754 results for infinities, signed zeros and invalid operations. Do not contract adjacent operations or trap on an exceptional float result. Kakoi exposes a single NaN with no observable payload or sign.

### Named types

A `type` declaration introduces a distinct nominal type. It uses `is` between the name and its definition; `=` remains the value-assignment operator. Two declarations with identical constraints can represent different concepts.

```text
type HP is int[0..100];
type Battery is int[0..100];

let battery: Battery = 80;
let wrong: HP = battery;            // compile-time error
let converted: HP = HP(base(battery));  // explicit conversion, 80
```

An untagged value can enter a named type if its base type is compatible and it satisfies the destination's constraints or boundary policy. Changing a nominal identity requires an explicit conversion such as `HP(base(battery))`. The only implicit change of name is the injection of a member into its declared [transition family](#type-transitions). An already named operand cannot silently enter an unnamed destination, including a plain `int` parameter. Use `base` to remove the name. Neither a constructor nor a successful membership test removes an existing identity. `base(x)` strips the outer nominal identity, retains any identities in nested values, and preserves lifetime restrictions.

For a completed scalar, `base` exposes its primitive type, including a fixed width, with tighter bounds kept as flow facts. For a pending integer arithmetic result it exposes `int`, even when the original name denotes a fixed width. For an aggregate it exposes the anonymous shape with unchanged components. For an enum it retains the defining enum's variant set as the underlying domain. Applying `base` to an unnamed value leaves its type unchanged. In every case the ordinary transfer rules still apply.

The [operator typing rules](#operator-typing-rules) preserve nominal identity separately from the mathematical result. The [expression evaluation rules](#expression-evaluation) determine when to apply a policy to an intermediate value.

```text
type HP is int[0..100];
type Battery is int[0..100];

let b: Battery = 80;
let bad: HP = b + 0;         // error, still carries Battery
let ok: HP = HP(base(b + 0));  // 80
```
### Additional constraints on a named type

Write `T[C]` here for a named type with any additional constraint, including an open or half-open interval. Its domain is the intersection of the domain of `T` and the values satisfying `C`. It keeps the identity and lifetime restrictions of `T`. A write directly to `T[C]` is always strict, even if `T` has a corrective policy. Check the original candidate against the intersection. Do not run the policy of `T` on either range. This rule applies to bindings, parameters, returns, fields and array elements. A constructor inside the candidate still finishes first. For a refined family the [starting tag rule](#update-order) also applies.

```text
type Hour is int[0..23] => wrap;
type Morning is Hour[0..11] => wrap;

let early: Hour[0..11] = 9;          // still an Hour
let hour: Hour = early;              // same identity
let bad: Hour[0..11] = 13;           // error, no wrapping
let late: Hour[0..11] = 25;          // error, no implicit Hour(25)
let ok: Hour[0..11] = Hour(25);      // accepted, already 1
let local: Morning = Morning(13);    // Morning(1), a distinct type
```

To give the intersection a corrective policy, declare a new type as in `Morning`. A binding declared as `Hour` and initialized from `early` retains the narrower bounds as flow facts.

### Declared types and flow types

The **declared type** fixes the permitted writes to a binding, including its nominal identity, domain and policy. The **flow type** describes the possible stored values at a particular point. It can narrow or widen within the declared type. A successful store updates the flow facts using the value *after* any boundary action. A move, expiry or invalidation removes the source's usable payload facts.

- Every binding annotation sets the declared type; omitting it is an error.
- The initializer is checked as a write to that declared destination. For example, with `Hour` above, `let next: Hour = Hour(23) + 1;` stores `Hour(0)`.
- The declared destination never silently drops a nominal identity or a lifetime restriction. Reassignment replaces old facts. At a join, the new flow domain must include every reachable incoming value. Track the [state of each binding](#binding-states) separately from its possible payloads.

```text
fn change(a: int[1..10], b: int[5..20]) {
    let mut x: int = a + b;       // declared int, flow int[6..30]
    x = 100;                  // accepted, flow int[100]
    let mut y: int[6..30] = a + b;
    y = 100;                  // error, declared bound is 30
}
```

### Array literal typing

For an array literal, a destination of type `array<E>`, including a named array type, supplies `E` to each element. Check each element as a write to `E`. This also gives `[]` its element type. A [literal membership test](#aggregate-literals-in-membership-tests) supplies the same context but performs no writes.

Every binding supplies an expected type. In expression positions without an expected element type, infer the element type before finalizing any element.

- If every element carries the same nominal identity, use that named type. Reject a mix of named and unnamed elements or different names. A typed destination can resolve a mix only through the usual write rules.
- For unnamed integers, discard the value ranges when choosing the element type. Preserve a fixed-width type only if every element has that same type after removing its range. For example, `u8[0..3]` and `u8[4..7]` give `u8`. Otherwise use `int`, including for mixtures of signed and unsigned types, different widths or a fixed-width value and an integer literal. Unnamed integer arithmetic already has type `int`.
- For other unnamed scalars, require a common base type and discard value refinements. Reject mixed numeric categories.
- Apply these rules recursively to nested array literals. Nested arrays must agree on the inferred element type, even when their lengths differ. Other unnamed aggregates must agree in field or element types. Reject a literal with no unique element type, including an uncontextualized `[]`. Infer each nested literal independently when the outer literal has no expected type. Thus `[[], [1]]` requires an annotation. For matching anonymous aggregate elements, remove only outer value refinements and retain invariant component types. All components must have a common underlying shape after this step.

The literal has type `array<E>`. Its flow facts record its length and a conservative union of the element domains **after** their writes. Preserve lifetime limits on each element. The initial length and observed values do not constrain later writes to a `let mut` binding whose declared array type is broader.

```text
let mut xs: array<int> = [1, 2];      // declared array<int>, flow array<int[1..2]>[len: 2]
xs = [3, 4];                      // accepted, element bounds now 3..4
xs = [];                          // accepted, xs supplies int
let empty: array<int> = [];       // accepted
let unknown = [];                 // error, missing declared binding type

let low: u8[0..3] = 1;
let high: u8[4..7] = 5;
let mut bytes: array<u8> = [low, high];  // array<u8>
bytes = [256];                    // error, outside u8
let mut numbers: array<int> = [low, 5];  // array<int>
numbers = [256];                  // accepted
```

### Writes of completed aggregates

**Core.** A literal receives its expected component types at the point of construction. Parentheses preserve that context. A binding, a selection, a draw, a completed constructor or a function call supplies an already constructed value. Passing such a value to a new destination does not construct its elements or fields again. A literal inside `base` has no expected component type from the outer expression. Calling `base` on a literal constructs that literal before removing its outer identity.

Array element types and record field types are **invariant** in a write of a completed aggregate. Check this rule at compile time for bindings, assignments, arguments, returns, constructors and nested component writes, even for empty arrays. Compare the static component types before considering flow facts or applying any outer policy.

- Arrays must have the same element type. Records must have exactly the same field names and the same type for each corresponding field. Match fields by name regardless of order.
- Compare types recursively. Require the same primitive type, including width and signedness, or the same nominal declaration. Include any direct component refinements in the comparison. Compare anonymous arrays and records by these same rules and enum types by their defining declaration.
- Compare resolved type expressions structurally, ignoring redundant grouping and the order of named conditions within a list. Constraints must match after decoding literal values. Compare records by field name, patterns by their original interiors, alternatives and set operands in source order, and signed zero bounds by numeric equality. Equal inferred bounds, equal cardinalities or proofs that two different expressions admit the same values do not establish type identity.

The outer aggregate still follows the ordinary nominal and boundary rules. For example, an `array<int>` can satisfy an outer length constraint if its length is proven. A write cannot change a nested identity, narrow or widen a component type, or replay a component policy. A call to `base` removes only the outer name. Both a move and a conversion preserve applicable lifetime limits.

For membership, compare the underlying payloads recursively across names, even inside an array or record. The candidate must have a compatible base shape. Even a successful test proves only value constraints. It cannot change component types. To change them, construct a new aggregate with the desired component destinations. Each source selection then follows the ordinary read rules.

```text
type Hour is int[0..23] => wrap;
type Clock is struct { hour: Hour; };

let raw: array<int> = [24];
let direct: array<Hour> = [24];         // stores Hour(0)
let bad: array<Hour> = raw;             // error, int differs from Hour
let rebuilt: array<Hour> = [raw[0]];   // stores Hour(0)
let sized: array<int>[len: 1] = raw;   // accepted, element type unchanged

let record: struct { hour: int; } = { hour: 24 };
let wrong: Clock = record;             // error, the field is already an int
let clock: Clock = { hour: record.hour };  // accepted, hour is Hour(0)
```

## Operator typing rules

**Core.** Check each expression before evaluating it. Track its base type, optional nominal identity, possible values and lifetime restrictions separately. A transition family additionally carries an origin variant. This chapter defines legal operand combinations and result types. [Expression evaluation](#expression-evaluation) specifies when intermediate values are checked against their domains.

### Scalar operators

The numeric categories are integer (including fixed widths), `float` and `rational`. Arithmetic requires one category across both operands. There is no implicit promotion between categories. Integer widths may differ because integer operators compute in `int`. A named fixed-width result retains its name and checks the width at the next destination. An expression literal uses its lexical category. The contextual interpretation of [rational constants](#rational-constraints) applies only to constraint constants and built-in reset arguments. In particular, use `1.0` for a floating-point operand. The explicit constructor `rational(n)` converts an unnamed integer to the exact ratio `n/1`. Other scalar constructions require the same numeric category or nonnumeric base. A scalar constructor accepting its own named type checks a pending result under the destination's policy, without a separate check of the operand first.

An implicit integer write across widths requires the ordinary destination check against the destination's representable range. A constructor such as `u8(256)` is strict. No conversion truncates high bits. A named width with an explicit policy can correct a mathematical result before storage. The integer-to-rational constructor takes its input by value and preserves its limits.

For an operator that preserves identity, a unary operator retains the operand's name. A binary operator on two unnamed operands yields an unnamed result. One named operand supplies its name, and two identically named operands retain that name. Two different names are a compile-time error, even if their value sets coincide. Check both operands before constant folding or short-circuit optimization. [Family arithmetic](#family-arithmetic) adds an origin check.

| Operator | Required operands | Result |
| --- | --- | --- |
| Unary `-` | Numeric | Same numeric category, preserve |
| `+`, binary `-`, `*`, `/` | Numeric, same category | Same numeric category, preserve |
| `%` | Integers | Integer, preserve |
| `!` | Boolean | Logical negation, preserve identity |
| `&&`, `\|\|` | Boolean | Boolean, preserve |
| `==`, `!=` | Comparable for equality | Unnamed `bool` |
| `<`, `<=`, `>`, `>=` | Comparable for ordering | Unnamed `bool` |
| `x in T` | A candidate and a type with a compatible underlying domain | Unnamed `bool`, with narrowing on success |

Comparisons require compatible bases and follow the same name compatibility rule as binary arithmetic but produce an unnamed truth value. Apply this check [recursively](#comparison-compatibility) to aggregates. Numeric comparisons require a single numeric category. They compare the computed operands directly. Membership can inspect a compatible payload across names without changing its identity. For `in`, allow any two integer types, matching non-integer primitives, or enums from the same definition. Arrays require recursively compatible elements. Records require identical field names with recursively compatible field types. Membership itself requires neither `Eq` nor `Ord`.

Integer division and remainder follow [Types and values](#types-and-values). Rational division is exact. As for integer division, diagnose a known zero divisor at compile time and stop a runtime division by zero before it supplies a result to any policy. Float arithmetic uses binary64 with rounding to nearest, breaking ties to even. Floating-point zero divided by zero yields NaN. A nonzero finite float divided by a signed zero yields infinity with the sign determined by the operand signs. No operator in this table implicitly concatenates strings or arrays.

```text
type Temperature is float[0.0..100.0];
type Percentage is float[0.0..100.0];
type Enabled is bool;
type Authorized is bool;

let t: Temperature = 20.0;
let e: Enabled = true;
let p: Percentage = t + 0.0;        // error, still Temperature
let a: Authorized = !!e;             // error, still Enabled
let ok: Percentage = base(t) + 0.0;  // accepted
```

### Boolean results and boundary policies

The truth tables of `!`, `&&` and `||` apply to the actual operand values. A logical result keeps its nominal identity for type checking. Identity alone cannot invoke a boundary action. A short-circuited operand contributes its static type but no value, policy effect or lifetime cost.

Every implicit write to a boolean destination requires proof that the computed truth value satisfies the destination. This applies equally to literals, variables, function results, comparisons, membership tests and logical expressions. It covers initialization, inference, reassignment, parameters, returns, elements and fields. Reject an unproven write even if the destination has a corrective policy. A guard can supply the required proof for an unchanged candidate. Only an explicit boolean constructor `T(expr)` may request correction. The constructor completes before the surrounding operation consumes its value. Neither form bypasses nominal compatibility.

```text
type Yes is bool[true] => respawn(true);
type No is bool[false] => respawn(false);
let y: Yes = true;
let n: No = false;

print(false && y);        // false
print(true || n);         // true
print(!y);                // false
if (false && y) { print(1); }  // no output
let raw: bool = base(false && y);  // unnamed false
let forced: Yes = Yes(false && y);  // explicitly corrected to true
let bad: Yes = false && y;      // error, Yes excludes false
let literal: Yes = false;  // error
let test: Yes = 1 == 2;    // error
let member: Yes = 2 in int[0..1];  // error
let negated: Yes = !true;  // error
let fixed: Yes = Yes(1 == 2);   // explicitly corrected to true
```

A condition, another logical operator or a direct observation such as `print` uses the computed truth value without correction. This takes precedence over the general observation rule. `!!y` retains the identity `Yes` and evaluates to true. Assigning it to an unrelated named boolean type still requires an explicit conversion.

### Equality and ordering

`Eq` means equality is an equivalence relation. `Ord` means a total order consistent with equality and implies `Eq`. These are compiler-checked capabilities. Kakoi v0.4.0 has no user-defined comparison implementations. Named refinements inherit their base capabilities, subject to the float rule below. Nominal compatibility is a separate check.

| Domain | `Eq` | `Ord` and comparison rule |
| --- | --- | --- |
| Integers, rationals | Yes | Numeric order |
| `bool` | Yes | `false` precedes `true` |
| `char`, `string` | Yes | Scalar order and lexicographic scalar order, respectively |
| Enum | Yes, by variant | No implicit order, even when enumeration order is defined |
| Record | If every field has `Eq`, by matching field names and values | No implicit order |
| Array | If its element type has `Eq`, by length and corresponding elements | Lexicographic if elements have `Ord`, with a proper prefix first |
| `float` | Only when NaN is excluded | Numeric order when NaN is excluded, treating both signed zeros as equal |

Use `Eq` for equality and `Ord` for ordering. As a scalar exception, two otherwise compatible floating-point operands may be compared when NaN is possible. In that case `!=` is true for a NaN operand and all other comparisons are false. This partial comparison does not confer `Eq` or `Ord`. A bounded float interval excludes NaN. `void` has neither capability.

For set operations, the two signed zeros represent one value. The [set operand check](#signed-zero-in-set-expressions) ensures that membership respects this equality when combining types. Count it once and use `+0.0` for enumeration, sampling and extrema, including zero components of composite values. This choice is independent of the spelling or order of alternatives. If replacing negative zero with positive zero would violate a predicate, reject any enumeration, draw or extremum operation that could produce that invalid representative. Ordinary arithmetic and storage preserve the sign of zero. For example, `1.0 / -0.0` is negative infinity.

An array declaration with `unique: true` requires `Eq` on the element type. Either sorting direction requires `Ord`. Check capabilities at declaration time, even for an empty array. For a record with two comparable fields, uniqueness uses both fields. A sorting constraint cannot guess a primary field.

```text
type Person is struct {
    name: string;
    age: int;
};
type Roster is array<Person>[unique: true];  // accepted
type Ranked is array<Person>[sorted: asc];  // error, Person lacks Ord
```

#### Comparison compatibility

For `==` and `!=` require equality compatibility. For `<`, `<=`, `>` and `>=` require ordering compatibility. Check the two static types recursively **before** inspecting lengths, values or a common prefix.

1. At every level, if both operands have names, they must denote the same nominal declaration. One unnamed operand is allowed. Different refinements of one name need not have equal or overlapping bounds. Require the requested capability on both types, subject only to the top-level scalar float exception above.
2. Scalars must have compatible bases under the [scalar rules](#scalar-operators). Integer widths may differ. Enum variants must belong to the same enum.
3. Two arrays require the same comparison relation on the element types, including for empty arrays. Once the types pass, unequal lengths imply inequality. Ordering uses the lexicographic rule above.
4. Two records support equality only. Require the same field names and apply equality compatibility to each corresponding pair by name. Declaration order does not matter. Reject any other pairing of shapes.

A comparison performs no component conversions. [Writes of completed aggregates](#writes-of-completed-aggregates) require invariant component types. Membership can inspect compatible payloads across names. Neither rule changes comparison compatibility.

```text
type HP is int[0..100];
type Battery is int[0..100];
let h: HP = 50;
let b: Battery = 50;
let low: HP[0..49] = 25;
let high: HP[50..100] = 75;
let lows: array<HP[0..49]> = [low];
let highs: array<HP[50..100]> = [high];
let left: struct { items: array<HP>; } = { items: [h] };
let right: struct { items: array<Battery>; } = { items: [b] };

print([h] == [b]);                    // error, HP and Battery
print([base(h)] == [base(b)]);        // true
print(lows < highs);                  // true
print(left == right);                 // error at field items, then element
```

### Other expression forms

| Form | Typing rule |
| --- | --- |
| `(e)` | Preserve all information about `e`. Parentheses introduce no write. |
| `a[i]` | An unnamed integer selects the element type of an array or a `char` from a string. [Index evaluation](#index-evaluation) checks the position and observes the index separately from the selected path. |
| `r.f`, `E.variant` | Select the declared field type or the enum type, following [name resolution](#names-and-scope). |
| `T::min`, `T::max`, `T::size` | The extrema have type `T`. The size is an unnamed `int`. See [set operations](#set-operations). |
| `f(args)` | Check the arity and each parameter destination. The result has the declared return type. `print` accepts any number of non-`void` values and returns `void`. |
| `T(e)`, `base(e)` | Construct a checked `T`, or expose the underlying value by explicitly removing its outer identity. Neither operation removes lifetime limits. |
| `?T`, `n?T` | A value of `T` or an `array<T>` of length `n`, subject to [sampling requirements](#drawing-values). |
| `x = e;`, `x += e;`, `x -= e;` | Statements with no result. Require a mutable destination. Only plain `=` can [reinitialize a moved binding](#binding-states). A compound assignment uses the corresponding binary operator and writes back once. |
| `odds { ... }`, `typeof(e)` | Extensions. The former yields `rational`. The latter observes the active family member and returns its declared name as a `string`. |

Use [array literal typing](#array-literal-typing) for both contextual and standalone array expressions. A record literal uses the declared fields of its destination or derives an unnamed record shape from its entries. For a standalone field, use the component type that a one-element array literal containing that entry's expression would derive. For writes of existing arrays and records, follow [writes of completed aggregates](#writes-of-completed-aggregates). Field names must be unique. A `void` result cannot appear where a value is required.

In type position, `A | B`, `A & B` and `A \ B` form the union, intersection and difference of compatible value sets. Forming the type does not evaluate a candidate. Testing a candidate against it follows the left-to-right membership rules. In a `family` declaration, `|` instead separates the members of a tagged type. The [set rules](#set-operations) specify precedence and identity.

## Expression evaluation

**Core.** Follow the expression tree defined by the [grammar](#programs-and-expressions). Calls, field access and indexing bind most tightly, followed by prefix operators, multiplicative operators, additive operators, comparisons and membership, conjunction, then disjunction. Binary arithmetic and logical operators at equal precedence group to the left. Comparisons do not chain. A draw binds at the postfix level. It requires parentheses before a subsequent selector, as specified under [programs and expressions](#programs-and-expressions).

### Order and effects

1. Resolve names and check types, including unevaluated branches. Apply the [static diagnostic rules](#minimum-static-checks) even when an optimizer can remove code. Optimizations must preserve diagnostics, draw counts, lifetime effects and observable results.
2. Evaluate operands once, left to right. Evaluate arguments, array elements and record entries in source order. For `&&` skip the right operand when the left is false. For `||` skip it when the left is true. A skipped expression performs no reads, moves, boundary actions or draws.
3. For each evaluated operand, check liveness and account for reads or transfers under the [lifetime rules](#reads-moves-and-writes). Compute the operator's result with its identity, origin and inherited limits. Do not apply a destination policy between arithmetic operators.
   An operation requires each saved operand to remain live until use. Check all applicable deadlines again before using saved operands or entering a function after argument preparation. A value that expires while a later operand runs cannot supply a result. Do not reread earlier operands or refund effects. A short-circuit decision consumes its left operand immediately when the right side is skipped.
4. At a destination or observation described below, resolve any pending result. A failed operation stops the expression before the next operand. Completed reads, moves and draws are retained. A failed write commits no destination change. See [atomic replacement](#atomic-replacement) for the interaction with elapsed time and source effects.

### When a value becomes final

A pending result can temporarily fall outside its named type. The evaluation context determines whether to inspect its raw value, check it strictly or apply a destination policy. An implementation must never silently erase the name to avoid that policy.

| Context | Required behavior |
| --- | --- |
| Further arithmetic, unary negation, logical negation, comparison or `in` | Use the unadjusted intermediate. Membership tests the original candidate, including its nested fields, without applying boundary policies. |
| `base(e)` | Remove the outer name from the pending result without applying its policy. A constructor already evaluated inside `e` remains effective. |
| Binding, reassignment, constructor, typed parameter, return, element or field | Use the declared destination exactly once. Check nominal compatibility before any correction. [Implicit boolean writes](#boolean-results-and-boundary-policies) and [direct refinements](#additional-constraints-on-a-named-type) are strict. |
| Condition, short-circuit decision or direct observation of a logical result | Use the [computed truth value](#boolean-results-and-boundary-policies) directly. |
| Other observations, including `print(e)`, selection from a constructed aggregate and `typeof(e)` | Finalize a pending named value under its own policy. A strict violation cannot be printed. |
| Parentheses | No check or conversion by themselves. |

A pending result carries its name even when a short-circuit operator skips one operand. The skipped operand contributes no runtime lifetime limits. For an ordinary destination follow [boundary behavior](#boundary-behavior). For a family use [update order](#update-order). Each typed argument is finalized before evaluating the next argument. Conditions require a boolean base. For a logical operator, use the left operand's truth value to decide whether to evaluate the right operand. Each `print` argument is an [observation](#ownership-and-observation-of-aggregates). Follow [output evaluation](#output-evaluation) before emitting the line. When constructing an aggregate, finalize typed fields and elements before applying aggregate constraints. [Literal membership](#aggregate-literals-in-membership-tests) performs validation without construction. A completed constructor, binding or function result already contains a valid value. Observing that value does not replay the previous policy.

```text
type Hour is int[0..23] => wrap;
let h: Hour = Hour(23);

print(h + 1);            // 0
print(base(h) + 1);      // 24
print(base(h + 1));      // 24
print(base(Hour(24)));   // 0
print(h + 1 in Hour);    // false
print(h + 1 == 24);      // true
print(h + 1 - 1);        // 23
```


### Output evaluation

Evaluate, finalize and observe each argument of `print` once, from left to right. Use the [context rules](#when-a-value-becomes-final) before formatting. Prepare the text for every argument before emitting any part of this call's output. Formatting never invokes a boundary action, draws a value or takes ownership. A later failure suppresses this call's entire output, including its newline. Effects already performed, including output from nested calls, remain in effect.

With the lifetime extension, retain each prepared argument's effective deadline. Immediately before emission, check all those deadlines at the same instant. If any has been reached, fail without emitting the line. This final check neither reads the source again nor spends another use. A successfully prepared last read may therefore be printed while its deadline still permits it.

Write UTF-8 with an LF terminator, including for `print()` with no arguments. Render integers in decimal with no leading zeros or plus sign, booleans as `true` or `false`, characters and strings as their decoded scalars, and enum values as the unqualified variant name. Display a family value by its integer payload. Type names and lifetime metadata do not appear in output.

For floats use `NaN`, `Infinity`, `-Infinity`, `0.0` and `-0.0` for the corresponding exceptional values and zeros. For other values choose the positive decimal with the fewest significant digits that rounds to the magnitude in binary64. Break ties by nearest exact decimal to the magnitude, then even last significant digit. Use ordinary decimal notation, with a zero before a leading decimal point and `.0` for integral values. Use no exponent, grouping or redundant zeros. Prefix a minus sign for negative values.

Format array elements in index order between `[` and `]`. Format record fields as `name: value` in ascending order of field name by ASCII code between `{` and `}`. Use a comma and one space between entries, with no extra space inside delimiters. Apply these rules recursively, including [rational formatting](#exact-rational-output). Field display order does not affect evaluation order.

```text
let half: rational = rational(1) / rational(2);
let thirds: rational = rational(2) / rational(3);
print([half, thirds]);                 // [1/2, 2/3]
print({ z: thirds, a: half });         // {a: 1/2, z: 2/3}
```


### Index evaluation

**Core.** Both arrays and strings use zero-based indexing. A position is valid exactly when `0 <= i` and `i < length`. Array length counts elements. String length counts Unicode scalar values. A named integer must lose its outer name explicitly, for example through `base`.

1. Evaluate the receiver once, retaining its path or temporary. Resolving the receiver does not observe the entire aggregate. Keep the receiver available until the selection finishes. An index expression may read the receiver but must not move it while the selection is in progress.
2. Evaluate the index expression once and observe its integer value. With lifetime limits, apply [index permissions](#index-permissions) before using that value, including for a bounds check.
3. Check the position before continuing to the next selection. An invalid position fails without reading a selected payload. Do not refund completed operand effects. A statically known invalid position is a compile-time error.
4. Extend the path through the selected element or scalar. In a chain such as `rows[i][j].name`, repeat the index steps left to right, then read the completed path once. A failed step prevents evaluation of later indices. Parentheses do not split a path. Storing an intermediate value ends the path.

```text
let rows: array<string> = ["Aハ", "Bム"];
print(rows[0][1]);                   // ハ
print(rows[1][1]);                   // ム
print(rows[0][1 / 2]);               // A, integer division yields 0
```

### Aggregate literals in membership tests

When an array or record literal is the immediate candidate of `in`, use the tested type to resolve its structure and component types, including an empty array. This is a validation context. It introduces no element or field writes. Evaluate and observe every component once in source order, recursively through nested literals. Once evaluation succeeds, test the saved uncorrected payloads under the [membership order](#membership-and-narrowing). Parentheses preserve this context. A failed component constraint makes the test false. Incompatible base types remain a static error.

An explicit constructor, a completed function call or an existing binding supplies its already computed value. Ordinary aggregate construction outside a test still finalizes each component before checking the enclosing constraints. A test never undoes an earlier correction.

```text
type Hour is int[0..23] => wrap;
type Clock is struct { hour: Hour; };
let h: Hour = Hour(23);

print([h + 1] in array<Hour>);       // false, candidate contains 24
print({ hour: h + 1 } in Clock);    // false
print([Hour(24)] in array<Hour>);   // true, constructor produced 0
let stored: array<Hour> = [h + 1];   // stores 0
print(stored in array<Hour>);       // true
let mixed: array<Hour> = [h, 24];   // accepted, stores 23 and 0
let explicit: array<Hour> = [h, 24]; // accepted, destination supplies Hour
```

## Constraints

### Ranges and alternatives

**Core.** A square bracket includes its endpoint. A parenthesis excludes it. An omitted endpoint leaves that side unbounded within the base type. A range is a set, so duplicate alternatives count once.

```text
type Age is int[0..150];
type Port is int[1..65535];
type Index is int[0..10);
type Positive is int[1..];
type NonPositive is int[..0];
type Odd is int[1..100 step 2];
type ValidID is int[1..100 | 200..300];
type Probability is float[0.0..1.0];
type Enabled is bool[true];
type Method is string["GET" | "POST" | "DELETE"];
```

A range `(a..b]` excludes `a` and includes `b`. An empty interval admits no values. In a list of scalar alternatives, `|` separates points or closed spans. In a type-valued condition such as `string[chars: Upper | Lower]`, it forms a union. For example, `ValidID` excludes every value from 101 through 199. A point such as `true` denotes a singleton. Range bounds must be constants of a compatible base type, with the contextual rule below for rationals. Integer `step` requires a positive, constant integer and a finite included lower endpoint. In the example, `Odd` contains 1, 3, …, 99. A nonpositive step is a declaration error. Every floating-point span, including a one-sided span, excludes NaN. An omitted side includes the corresponding infinity when it belongs to the base.

A point uses the same base compatibility check as an endpoint. Each integer literal is compatible with any integer width. Other literal categories must match the base exactly, subject to the rational rules below. Spans require an ordered scalar base and use its comparison order. Intersect the denoted set with the underlying domain, including any width limits. Thus `u8[250..300]` ends at 255. If a side is omitted its delimiter has no effect on membership. Reversed bounds give an empty set. Distinguish the empty set from an invalid declaration, which must be diagnosed even in a union.

Allow `step` only on integer spans, including count spans. Require an explicit included lower endpoint `a` and admit precisely the values `a + k * step` for nonnegative integers `k` within the span. Apply the stride before intersecting with the base. Every endpoint of `len` or `bytes` must be a nonnegative integer. `chars` requires a character domain, and `lex` requires string endpoints. Only `len`, `unique` and `sorted` apply to arrays. The string table lists all conditions applicable to strings. Other types cannot use a condition list.

#### Rational constraints

**Core.** Resolve the destination's underlying type before interpreting a singleton, range endpoint or [reset constant](#reset-constants). For `rational` and named refinements of it, each such constant must have one of these forms.

- A decimal integer `n` denotes the exact value `n/1`. The only explicit sign is a leading minus.
- A fraction `n/d` denotes the exact ratio of an optionally negative integer numerator and an unsigned, strictly positive integer denominator. Reject zero denominators at compile time, even in empty intervals. A sign on the denominator, a decimal point or an expression in place of either integer is invalid.

Use arbitrary-precision integer arithmetic. Reduce by the greatest common divisor and represent zero as `0/1`. Compare values exactly. Use the same normalization for [output](#exact-rational-output). Equivalent fractions count once in a set and denote the same decoded bound in a [component type](#writes-of-completed-aggregates). The fraction form is invalid for all other bases, including length and byte counts. A rational range cannot specify `step`.

Every rational interval containing two distinct points is infinite, even with two finite bounds. An open end admits no extremum at that end. A closed singleton and a finite list of points are eligible for the ordinary [finite set operations](#supported-operations). Apply those rules to the final value set after any further restrictions.

```text
type Chance is rational[0..1];
type Half is Chance[0..1/2];
type Middle is rational[1/3..2/3];
type Choices is rational[-1/2 | 0 | 1/2 | 2/4];

let half: rational = rational(1) / rational(2);
print(half in Half);                  // true
print(half in Middle);                // true
print(Choices::size);                 // 3
print(1 / 2);                         // 0, integer division
let bad: Chance = 1;                  // error, an expression still has type int
```

This syntax does not introduce a fraction token or an expression literal. Whitespace around `/` does not change its meaning. In an expression, including a predicate, an index or a constructor argument, `/` remains the [arithmetic operator](#scalar-operators). Use `rational(1) / rational(2)` for an exact half. A rational destination never converts an integer expression implicitly. The built-in `respawn` action uses the `constant` production for its argument.

### Characters and strings

```text
type Upper is char['A'..'Z'];
type Lower is char['a'..'z'];
type Digit is char['0'..'9'];
type Alphabet is Upper | Lower;
type AlphaNumeric is Alphabet | Digit;

type Username is string[len: 3..16, chars: AlphaNumeric];
type PIN is string[len: 4, chars: Digit];
type SourceFile is string[len: 5..255, suffix: ".koi"];
```

```text
type ShortLabel is string[len: 1..8, bytes: 1..12];
type ProductCode is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];
type Initials is string[len: 2, chars: Upper, lex: "AA".."AZ"];
```

`Initials` uses `Upper` from the previous block and includes both endpoints. `ProductCode` illustrates the pattern syntax.

Character ranges follow Unicode scalar order and skip surrogate code points. Strings are compared as stored, without implicit normalization or case folding.

| String constraint | Required condition |
| --- | --- |
| `len` | The number of Unicode scalar values equals a given count or lies in a given range. |
| `bytes` | The length of the UTF-8 encoding satisfies the count or range. |
| `chars` | Every scalar belongs to the specified character set. |
| `prefix`, `suffix` | The string starts or ends with the given sequence, respectively. |
| `contains` | The given sequence occurs contiguously. |
| `lex` | The string lies in a lexicographic interval under scalar order. A proper prefix sorts first. |
| `pattern` | The entire scalar sequence matches the [pattern](#pattern-syntax). |

`"Saku0512"` belongs to `Username`. `"ab"` is too short and `"abc!"` contains a disallowed character. `"0007"` belongs to `PIN` and retains its leading zeros. The single character `"ハ"` has length 1 and takes 3 UTF-8 bytes. The sequence `"e\u{301}"` has length 2 even if it appears as one glyph.

#### Pattern syntax

Kakoi v0.4.0 supports a regular subset over Unicode scalars. Parse alternatives separated by `|`, each a nonempty concatenation of atoms. An atom is a literal scalar, `.`, a character class or a parenthesized group of alternatives. A dot matches one scalar, including a newline. Permit one optional `^` at the beginning and one optional `$` at the end of the complete pattern. Matching always covers the whole string, even without anchors. No flags, captures, backreferences or lookaround are available.

An atom can have one postfix quantifier. `?`, `*` and `+` mean zero or one, zero or more and one or more repetitions. `{n}`, `{n,}` and `{n,m}` specify exact, lower-bounded and inclusive bounded counts in ASCII decimal, with `0 <= n <= m` when both are present. No whitespace is implicit. Reject empty alternatives, empty groups, an empty pattern and malformed quantifiers.

A class between `[` and `]` contains one or more scalars or inclusive scalar ranges `a-z`. An initial `^` complements the class. Reject descending ranges and unescaped hyphens outside a range separator inside a class. Escape a literal `]` in a class. Within a class other punctuation is literal except for the delimiter, backslash and the special positions just described. Outside a class the metacharacters are `.` `^` `$` `|` `?` `*` `+` `(` `)` `[` `]` `{` `}`. In either context a backslash can quote any of these, `/`, `-` or a backslash. Also accept `\n`, `\r`, `\t` and the scalar escape `\u{hex}` as in strings. Reject unrecognized escapes and unbalanced delimiters at declaration time. Interpret a pattern by the set of strings it accepts, independent of search order.

### Arrays, records and enums

```text
type Lottery is array<int[1..43]>[
    len: 6,
    unique: true,
    sorted: asc
];

type Period is struct {
    start: int;
    end: int;
} where value.start <= value.end;

type Coin is enum { Heads, Tails };
```

Array constraints apply after each element meets its element type. `len` counts elements. `unique: true` requires pairwise distinct elements. `sorted: asc` requires nondecreasing order and `sorted: desc` requires nonincreasing order. Combining uniqueness with ascending order makes the order strictly increasing. A sorting constraint validates the supplied order without rearranging it.

A record must contain each declared field exactly once. The checker validates each field before testing relationships among fields. Thus `{ start: 4, end: 4 }` belongs to `Period` and `{ start: 5, end: 4 }` fails. An enum value names one declared variant, for example `Coin.Heads`.

Each enum definition introduces a distinct underlying variant domain, including an inline definition. A named enum alias or refinement retains that domain but has its own nominal identity. `E.v` constructs the named enum from that variant, checking the declared constraints and limits. Only a name whose underlying type is that enum can qualify a variant. A missing variant is a static error.

### Predicate refinements

A `where` clause can further restrict any value type. Within it, `value` denotes the candidate after the base constraints have passed. The predicate must return `bool` and must be pure and terminating. It cannot sample, read a clock, mutate state or perform I/O. The [termination rules](#termination-of-constraint-checks) apply to its callees as well.

```text
type Even is int where value % 2 == 0;

type Identifier is string[len: 3..16, chars: AlphaNumeric] where {
    value[0] in Alphabet
};
```

Here `Alphabet` and `AlphaNumeric` come from [Characters and strings](#characters-and-strings). The [index rules](#index-evaluation) apply inside predicates. The length check guarantees that the first character exists before the predicate runs. `"A12"` qualifies and `"1AB"` fails. A predicate must terminate with a truth value or a diagnostic. A potential runtime error such as division by a variable does not, by itself, make the declaration invalid. If evaluation fails, propagate the failure. Do not replace it with false. A statically known failure on a required check is a compile-time error.

## Static checking

**Core.** Kakoi v0.4.0 defines one reference analysis for each enabled set of extensions. The inputs are the source bytes, the checking mode (executable or declaration fragment) and the enabled extensions. Given those inputs, every completed check must produce the same acceptance decision and, on rejection, the same [primary diagnostic](#primary-diagnostic). An [incomplete check](#conformance-and-limits) supplies neither decision. A different solver, build mode, target, locale or optimization level cannot change these rules.

Throughout the specification, *known*, *possible*, *reachable*, *proven* and *cannot establish* in a static requirement refer to the rules below and the explicit rules for the construct. A fact is available only through these rules. Implementations need not store the reference representation or perform the steps literally. The reference analysis defines the observable answer.

### Minimum static checks

Check the entire module, including uncalled functions. The list below groups obligations by scope. Use the [diagnostic phases](#primary-diagnostic) to order failures.

1. Decode, scan and parse all input. Verify extension availability and entry point requirements. Resolve declarations, names, dependencies and scopes. Check arity, types, mutability, policy applicability, invariant components, capabilities, constant declarations and restrictions on pure contexts. These checks include both arms of a branch, skipped operands, empty loop bodies and code following a return.
2. Check each closed constant subexpression independently, including one nested in a skipped expression. Use literals, constant metadata, immutable constant bindings and deterministic built-ins with fully known inputs. Evaluate with the specified arithmetic, short-circuiting, membership order and finalization contexts. A constant binding must have such an initializer and no restrictions. This classification is transitive. A singleton flow domain alone does not make a binding constant. Exclude mutable reads, ordinary function calls, live draws and time. Apply the separate rules for calls inside required validation and exact probability. A strict constant write is a check even in dead code.
3. Check reachable operations with the flow rules below. Start each function with its declared parameter domains, independently of its callers. Analyze a possibly empty parameter domain unless the rules establish emptiness. No call-site specialization can rescue a rejected body. Check return coverage at every reachable normal exit. An absent flow path creates no use, move, counter charge or flow-dependent proof obligation.

For example, `false && (1 / 0 == 0)` contains an erroneous closed division, even though the outer expression evaluates to false. In `false && (x in T)` the right operand must type-check but requires no available read of `x`. Checking an isolated subexpression never spends a runtime allowance, changes a binding or executes a user-visible effect.

### Reference facts

At each program point retain the reachable alternatives described under [control flow](#control-flow-and-calls). Within each alternative, use the following facts. Keep declared types, nominal identities, pending results and component descriptors separate from payload facts.

| Source of evidence | Required result |
| --- | --- |
| Literal, constant metadata or known unrestricted input | Keep the exact value, including the sign of floating zero. With exact operands compute the specified deterministic built-in result or the specified failure. |
| Parameter or ordinary function result | Start from the declared domain, including its intrinsic constraints. Do not infer a narrower payload from the callers or the body. Transfer lifetime evidence separately. |
| Initialization or reassignment | Record the result after validation and correction. Replace the previous payload facts. Invalidate tests tied to the old value even if the same expression occurs on the right. |
| Draw | Keep the entire admitted support, ignoring multiplicities for type checking. A counted draw has its specified length. No draw is a compile-time constant. The [odds rules](#exact-probability) retain multiplicity and correlation. |
| Array, record or string | Retain known lengths and byte counts, element domains by known index, field facts by name and the union of element domains for an unknown index. A selection uses the facts of every possible valid position. Check bounds separately. |
| Enum or family | Retain possible variants or tags. Equal family origins require the same unchanged origin or the same singleton tag on each alternative. Membership alone supplies no origin. |
| State and limits | Retain binding state, ownership, active tags, activation histories, path restrictions, shared counter identities, balances and charges already paid in the current observation. Never turn a payload fact into permission. |

The exact-operand rule takes priority. Otherwise apply the [integer rules](#range-inference) before any finite enumeration of arithmetic operands. For other deterministic built-in operations without a more specific rule, when all input domains have [finite covers](#domain-evidence), take the union of the results over their Cartesian product in operand order, with the short-circuit and guard rules below. This step computes payload facts only. It does not duplicate operand effects. Where order matters, use enumeration order, visiting negative zero before positive zero for ordinary computations that can distinguish them. Keep a possible runtime failure separate from the successful values. An operation with a prescribed static error still fails that check.

For integer or rational division and integer remainder, reject if the successful divisor domain is proven nonempty and contains only zero. For indexing, reject if the facts establish at least one possible receiver and index pair and exclude every in-bounds pair. If safety and definite failure are both unproved, check the condition at runtime and propagate only successful results. Do not apply the integer zero rule to binary64.

For a comparison against a constant, determine the possible truth values by the two branch intersections below, including on infinite domains. Retain an outcome whenever emptiness of its intersection is unproved. A known length or byte count supplies its exact value for the corresponding constraint check. For an explicit conversion keep the image of the known inputs under the specified conversion. For `base`, keep the payload facts subject to the [disclosure rule](#primary-diagnostic). When a nonconstant conversion has neither a finite cover nor a specific range rule, use the full target domain on success.

If no more specific rule applies, use the entire result domain guaranteed by the operator, including exceptional values. For an unfinished result use its underlying computation type without imposing the named destination's bounds. Retain independently established shape, identity and guard facts. Do not infer an algebraic identity, the inverse of an arbitrary expression, a relation between operands or properties of a helper's implementation. Exact constants, unchanged membership witnesses, specified origins and shared lifetime identities keep the meanings given in their own rules.

### Range inference

For a nonconstant integer operation use the least enclosing interval of each operand separately, including unbounded ends. Unary negation reverses and negates the endpoints. For finite intervals `[a..b]` and `[c..d]`, addition yields `[a+c..b+d]`, subtraction yields `[a-d..b-c]` and multiplication takes the minimum and maximum of `a*c`, `a*d`, `b*c` and `b*d`. In general take the least interval enclosing the mathematical results on the two intervals, including for division and remainder with zero excluded from the divisor. Check the divisor separately. A divisor known to be zero is an error. A possibly zero divisor requires a runtime check. Never narrow an arithmetic result by enumerating only reachable operand pairs or by retaining a stride through arithmetic.

```text
fn calculate(a: int[1..10], b: int[5..20]) {
    let sum: int = a + b;         // flow int[6..30]
    let difference: int = a - b;  // flow int[-19..5]
    let product: int = a * b;     // flow int[5..200]
}
```

A direct copy keeps its known domain, including holes and stride, subject to the [disclosure rule](#primary-diagnostic). If an opaque predicate prevents determination of a tight operand interval, use the enclosing interval before that predicate, intersected with independently available range facts. Arithmetic may lose those facts. In particular, for `x: int[0..9]`, the expression `x - x` yields `[-9..9]` even though its runtime value is always zero. Assigning it directly to `int[0..0]` requires rejection with `MissingEvidence`. Binding the result and testing that binding supplies the missing evidence.

```text
fn cancel(x: int[0..9]) {
    let difference: int = x - x;
    if (difference in int[0..0]) {
        let zero: int[0..0] = difference;
        print(zero);
    }
}
```

### Control flow and calls

- Split at a condition into its possible true and false outcomes. Eliminate a path only for a known result, an empty intersection established by the domain rules, an earlier exit or an earlier unconditional failure. For comparison of an unchanged scalar binding with a constant on either side, intersect each branch with the values yielding its actual truth result. Include NaN on the appropriate branch. Apply the true facts of the left operand to the right of `&&` and its false facts to the right of `||`. Keep the skipped path without effects from the right operand.
- On normal completion of `x in T`, keep the intersection on true and the difference on false. For an opaque predicate, retain the truth or falsity of that exact test on the current value without inferring other predicate relationships. A repeated test on that value still performs its required read. A fresh evaluation, including a second draw, has no such witness.
- At a join take the union of the incoming alternatives, excluding paths that returned or failed. Discard out-of-scope bindings. Preserve associations between states, tags, guards and shared counters on each alternative. A fact usable without splitting must hold on every remaining alternative. Compute expression facts separately on each alternative before combining candidates for a destination. Check state, ownership and definite counter denial on each reachable alternative, including the first failing use on a path that later stops. Equal alternatives may be merged. Never average balances or promote a possible move to a definite live state.
- For `for (x in T)`, use the exact sequence in [enumeration order](#supported-operations). Bind each iteration value as a singleton flow domain, transfer the body once for that rank and pass only normal exits to the next rank. An empty sequence preserves the entry state. There is no extra back edge after the last rank. A symbolic summary must give the same decisions, effects and outgoing alternatives. A partial expansion cannot stand for completion.

#### Function boundaries

Evaluate arguments and parameter writes in language order. For lifetime effects of a call, apply the callee's body to the incoming identities and balances, with declared payload domains. This propagation checks permission and state obligations and does not reclassify payload proofs.

At independent function entry a declared counter gives an upper bound. Its remaining count is unknown unless the upper bound is zero. At a call, substitute the actual balances, including shared identities. Subtract one per distinct charged identity on that path. An upper bound of zero establishes exhaustion. A positive upper bound alone cannot establish permission. Attribute a callee obligation that fails only under this substitution to the call, with the failed operation as a related span.

Project each normal return back to the caller, retaining shared charges, restrictions on the result and immediate observation receipts. A by-value move is effective at its specified transfer point.

Build the ordinary call graph from resolved calls in function bodies, including calls in dead code. For a call edge inside a recursive strongly connected component, use the declared result type, treat remaining counts and deadlines of reachable shared limits as unknown, and assume possible inherited restrictions on the result. Preserve definite moves and known exhausted limits. If an unknown restriction could change a copy into a move, retain both successor states. For a parameter with no declared restriction, the independent body check uses the declared type. The call-specific transfer must also account for inherited restrictions on the actual argument. An unresolved shared balance requires a runtime check against the actual shared counter, never a fresh allowance. No recursive summary may establish a new permission. Validation and probability contexts still require their own termination checks.

### Acceptance and missing evidence

An annotation creates an obligation. Check the ordinary type, nominal compatibility and [component invariance](#writes-of-completed-aggregates) before asking whether the value fits. For a reachable strict write, let `X` be the union of successful candidate domains at that occurrence across incoming alternatives and `D` the required domain. For a loop, each rank is a separate occurrence. Use the [domain rules](#domain-evidence) and guard witnesses. Ignore paths that cannot reach the write. If none remain, there is no flow write to check.

| Evidence, in order | Required decision for this obligation |
| --- | --- |
| A required validation raises an error | Reject with the specific evaluation error. A failed predicate evaluation is distinct from a false result. |
| Every candidate is proven to belong to `D` | Accept the write. |
| At least one candidate is established and all are proven outside `D` | Reject with `ConstraintViolation`. |
| Both outcomes are possible, or the rules cannot decide containment or disjointness | Reject with `MissingEvidence`. A guard or explicit permitted conversion is required. |

To check containment of a finite candidate set, validate the candidates in the specified order. Stop at the first evaluation error. In its absence classify the complete set, even when a partial overlap was seen earlier. Do not invoke predicates merely to collect optional diagnostic details.

Use the same classification for parameters, returns, constructor inputs subject to strict checking, component writes and declared destinations. The rules for [implicit boolean writes](#boolean-results-and-boundary-policies) and direct refinements of named types always take precedence over an inherited policy.

For a non-strict destination, partition by the specified failure classes. An applicable policy covers only its own class. A class that the rules cannot exclude remains possible. For the strict test, count covered candidates as admissible. A possible failure on an uncovered side still requires proof or a guard.

For a finite candidate cover, compute the successful post-action domain in candidate order, including the entire support of a permitted random action. For an infinite or undetermined cover retain the unchanged admissible part and the declared domain of each correction, narrowed to the endpoint for a clamp and the reset value for a constant reset. Propagate each possible final family tag separately. Validate final strict obligations before assuming their guarantees.

When a required correction fails for every possible input to a reachable operation, report `InvalidCorrection`. If only some inputs cause a dynamic action or route to fail, retain its prescribed runtime failure path. This does not authorize a possible strict violation. A successful correction must satisfy its postcondition before commit.

A check may be deferred only where the corresponding rule explicitly requires a runtime test. Examples include an unknown index, a possibly zero divisor, a time-dependent deadline, an unresolved counter balance and the result of a permitted dynamic action. Apply the runtime test at the prescribed point, preserving earlier effects on failure. An unproved strict write, a possible use after a move, an unproved family origin or an unavailable enumeration has no implicit runtime fallback. An explicit `in` test is a language operation and can supply evidence on its successful branch.

A permission check on a transfer follows the [rules for reads and moves](#reads-moves-and-writes). In particular, a zero remaining read count cannot by itself forbid a move. When the [disclosure rule](#primary-diagnostic) hides an initializer, a strict destination must still be justified by public evidence.

### Membership and narrowing

`x in T` determines whether `x` meets the value constraints of `T` without invoking a policy or changing the payload. An explicit test counts as one read of a stored candidate, even when it fails or the compiler knows the answer. Internal checks add no reads. The result is an unnamed `bool`. The true branch gains proof of membership for the tested value. A comparison with a constant can also narrow an interval.

For explicit `in`, complete the candidate observation before testing the target. This includes all paths of a stored aggregate, or all component expressions of a [direct literal](#aggregate-literals-in-membership-tests), even if the first component alone would decide the test. If evaluation fails, stop immediately. An early mismatch in validation never suppresses an operand effect.

Apply constraints recursively. For a set expression follow the [operand order](#set-operations). For a refinement check the inherited domain, then any additional constraint and finally its predicate. For an individual type atom check the underlying shape and primitive limits first. For an aggregate type atom, validate target element types by increasing index or target field types by ASCII field name. Apply the same target order to saved literal components. Test named conditions in ASCII order of condition name, checking `chars` from left to right. Test alternatives in source order. Stop at the first decisive result in each stage. A true left operand can settle a union, while a false left operand can settle an intersection or a difference. Propagate a failure of any executed check immediately. None of these internal steps performs another user read.

```text
type Port is int[1..65535];

fn showPort(raw: int) {
    if (raw in Port) {
        let port: Port = raw;
        print(port);
    } else {
        print("Invalid port");
    }
}
```

The binding would fail to type-check outside the guard. A check on one evaluation of an expression does not validate a second evaluation. Bind the result once and check that binding. Reassignment invalidates facts about the previous value. At a merge apply the [control-flow rules](#control-flow-and-calls) to the surviving paths.

The same rule covers runtime predicates. A successful `raw in T` proves the predicate for that unchanged candidate even when static analysis could not derive it. Membership never removes a different nominal type or overrides [component invariance](#writes-of-completed-aggregates). Use `base(raw)` to request a change of identity.

## Boundary behavior

**Core.** A policy belongs to the destination. It applies when initializing or assigning a binding, passing an argument to a typed parameter, returning a value to a declared result type, constructing a typed element or field, or calling `T(expr)`. A bare arithmetic expression has no destination policy.

Except for [families](#type-transitions), a declaration such as `type LocalHour is Hour;` takes the source value set and introduces a fresh identity with a strict policy by default. Additional constraints intersect that set. A direct refinement or a declaration based on a single named type retains its lifetime restrictions. Ordinary [set expressions](#lifetimes-of-set-results) have a separate rule. Use the [membership order](#membership-and-narrowing) for each validity check after the destination's component writes. A predicate or custom action sees the underlying candidate as `value`. Validating an existing value does not reapply its policy.

```text
type HP is int[0..100] => clamp;

let mut a: HP = 90;
a = a + 20 - 20;  // one write, 90

let mut b: HP = 90;
b += 20;          // first write, 100
b -= 20;          // second write, 80
```

A compound assignment reads the current value once, computes the result and performs one write on success. Apply the strict rule to every [implicit boolean write](#boolean-results-and-boundary-policies) and every write directly to [a refined named type](#additional-constraints-on-a-named-type). These writes require proof of membership and cannot invoke a boundary action. For a [transition family](#type-transitions), use the tag selection and update rules in that section subject to this restriction. For ordinary writes follow these steps. All stores remain subject to [operation permissions](#operation-permissions) when the lifetime extension is enabled.

1. Evaluate the candidate once and check type compatibility, including [component invariance](#writes-of-completed-aggregates) for completed aggregates.
2. If the candidate meets every constraint, store it unchanged.
3. If the write is strict, reject it. Otherwise classify the candidate using the rules below. An omitted direction is strict.
4. Apply the action once. If it is `die`, follow [invalidation](#invalidation-by-die) and stop here. For a value-producing action, validate its output against all destination constraints before committing the write. A failed action leaves the previous payload and variant intact. It does not refund reads.

### Classifying a failed check

For integer and character ranges, determine the lowest and highest admissible points after endpoint exclusion, stride and set operations, **before** applying a final `where` predicate. A candidate below the first point triggers `underflow`. One above the last triggers `overflow`. An interior gap or failed predicate has no direction. For a bounded discrete range without a predicate these extrema are exactly `T::min` and `T::max`. A side without a bound after intersection with the base cannot trigger a directional action.

For rational ranges, use the exact lower and upper bounds of the nonempty domain before the final predicate. A candidate below the lower bound or equal to an excluded lower bound triggers underflow. Apply the symmetric rule at the upper bound for overflow. Interior gaps and predicate failures have no direction. The general restrictions on directional actions still apply. For example, `rational[0..1/2] => clamp` may clamp to exactly `1/2`, while an interval excluding that endpoint cannot use `=> clamp`.

Against a finite float interval, positive and negative infinity exceed the upper and lower bounds respectively. NaN is unordered. It fails membership in the interval and cannot trigger either directional action. This includes `=> clamp`. Unless a whole-type `=> respawn` or `=> random` covers the failure, a write must prove NaN impossible or first guard against it. A statically known NaN fails a strict write to an interval. The unconstrained `float` type accepts NaN.

```text
type Unit is float[0.0..1.0] => clamp;
print(0.0 / 0.0 in Unit);  // false
print(Unit(1.0 / 0.0));    // 1.0
let bad: Unit = Unit(0.0 / 0.0);  // error, NaN has no direction
```

A directional action requires a known, nonempty ordered range with the corresponding bound. Reject such a declaration if that bound cannot be determined. An invalid interior candidate requires strict checking unless a whole-type action explicitly handles it. A string length constraint supplies no rule for padding or truncation.

Use directional policies only for integers, characters, floats and rationals. Classify failures against the domain after inherited constraints and before the current declaration's final predicate. For a single float span compare against the specified endpoints. Equality at an excluded endpoint triggers its direction. For a singleton use its value on both sides. For combinations of spans and set operations use the first and last admitted binary64 values. Only a finite bound can select a direction. A gap between alternatives has no direction. Reject a directional policy on a float domain admitting NaN, even if another constraint bounds its numeric values. A declaration that needs an unavailable bound is invalid. The short `=> strict` form is valid for every value type. Whole-type resets and random replacement do not require an ordered domain.

```text
type OddScore is int[1..100 step 2] {
    overflow => respawn(1);
};

let last: OddScore = OddScore::max;  // 99
let reset: OddScore = OddScore(100);  // 1, above the last admissible point
let gap: OddScore = OddScore(98);    // error, an interior gap
```

### Built-in actions

| Action | Meaning | Example |
| --- | --- | --- |
| `=> strict` | Require proof of membership. This is the default. | `int[1..6]` rejects 7. |
| `=> clamp` | Choose the exceeded endpoint of a closed bounded numeric interval. | 105 in the context of `[0..100]` becomes 100. |
| `=> wrap` | Cycle through a contiguous, closed integer interval. | 24 in the context of `[0..23]` becomes 0. |
| `=> bounce` | Reflect at each endpoint of a contiguous, closed integer interval. | 13 in the context of `[0..10]` becomes 7. |
| `=> respawn(c)` | Replace an invalid candidate with the checked [reset constant](#reset-constants) `c`. | `=> respawn(50)` resets an invalid score to 50. |
| `=> random` | Draw one valid replacement using the destination's sampling rules. | For a six-sided die, every replacement belongs to `[1..6]`. |

Omitting the policy is equivalent to `=> strict` for an ordinary type. A short directional policy covers both directions. The lifetime extension adds `=> die` for both directions on an eligible type. `evolve` requires an explicit direction. `=> clamp`, `=> wrap` and `=> bounce` require nonempty intervals without gaps or additional predicates. A singleton qualifies. Whole-type `=> respawn(c)` and `=> random` can also handle failures of other value constraints. The checker must reject incompatible policies, invalid reset constants and declarations that specify the same direction twice. A policy cannot repair a base-type mismatch or remove an incompatible nominal identity. If a candidate might fail on a strict side, the program must guard that side even when the opposite side has an action.

The interval requirements also apply to the corresponding directional forms. `clamp` requires finite endpoints. Use positive zero for a zero clamp endpoint. A candidate already in the domain keeps its original zero sign. Decide eligibility of `random` at declaration as for a single draw from the destination, ignoring its own corrective policy. A valid input consumes no draw. A failed check covered by `random` makes exactly one draw and keeps the candidate's applicable limits. Use [replacement accounting](#atomic-replacement) for an existing destination.

For an integer candidate `x` and inclusive endpoints `L` and `U`, let `mod(a, n)` denote the unique remainder in `[0..n-1]` for positive `n`. This definition works for negative inputs as well.

- **Wrap** computes `L + mod(x - L, U - L + 1)`.
- **Bounce** uses `d = U - L`. If `d = 0`, return `L`. Otherwise set `r = mod(x - L, 2*d)` and return `L + min(r, 2*d - r)`.

Reflection carries no hidden velocity. For `[0..10]`, both −3 and 23 reflect to 3. For a singleton interval, wrapping and reflection always return its only value.

#### Reset constants

Both `=> respawn(c)` and a directional `respawn(c)` use the declared destination as the context for `c`. For a rational destination, apply the [rational constant rules](#rational-constraints) to both forms. Thus `1` means exactly one and `1/2` means exactly one half. For every other destination, require a compatible literal of its base category and reject fractions even when they would reduce to integers.

Validate the constant at declaration time against the entire destination domain, including inherited constraints, open endpoints, gaps and the final predicate. Reject an invalid constant or one whose validity cannot be established. Never use the destination’s own policy to repair its reset constant. Apply the [termination rules](#termination-of-constraint-checks) to checks performed during validation.

At a [permitted destination](#boundary-behavior), a whole-type reset covers a failed value constraint. A directional reset covers only its own direction. Neither catches errors while evaluating a candidate or predicate, such as division by zero. The reset supplies the checked payload only. Preserve the destination's identity and all applicable permissions and deadlines. No reset can bypass the strict rules for implicit boolean writes or direct refinements.

In an action branch, a complete unparenthesized `respawn(...)` is reserved for the built-in action. Resolve it before looking up a same-named function. Reject malformed arguments, invalid denominators and type errors without retrying the function interpretation. To call a user function instead, parenthesize the whole expression as in `overflow => (respawn(1/2));`. With a compatible function in scope, ordinary integer division supplies zero as its argument.

```text
type Rate is rational[0..1] => respawn(2/4);
type Offset is rational[-1..1] {
    underflow => respawn(-1/3);
    overflow => respawn(0);
};

print(Rate(rational(2)));       // 1/2
print(Offset(rational(-2)));    // -1/3
print(Offset(rational(2)));     // 0
print(Rate(rational(1)));       // 1, already valid
```

### Independent directions

```text
type PlayerHP is int[1..100] {
    underflow => respawn(100);
    overflow => clamp;
};

let mut hp: PlayerHP = 95;
hp += 10;   // 100
hp -= 120;  // -20 triggers a reset to 100
```

The lower bound is deliberately 1. With a lower bound of 0, a result of exactly 0 would be valid and would never trigger `underflow`.

### Custom actions

A directional action can be a pure expression. Here `value` denotes the original out-of-range result.

Check the expression against the destination's underlying shape. Its result must be unnamed or have the destination's own nominal identity, without an implicit change of numeric category or a component conversion. Use its raw pending payload for the single final validation. Do not invoke its policy again. Explicit constructors inside the action still finish first. The candidate visible as `value` has no outer name, uses `int` for a mathematical integer candidate, and keeps nested identities. The same view is used in predicates after the base checks.

```text
type Money is int[0..10000] {
    underflow => 0;
    overflow => value / 2;
};

let saved: Money = Money(15000);    // 7500
let invalid: Money = Money(30000);  // compile-time error, 15000 is still too large
```

An implementation must reject a statically known failure. If an explicit action computes an invalid result at runtime, the write fails with a diagnostic. The implementation must never retry a failed correction.

### Termination of constraint checks

A custom action must be pure and terminating, just like a `where` predicate. At compile time, follow the dependencies of each check and action through function calls, constructors, typed writes, implicit boundary actions and further predicate evaluations. Include calls reachable through another type. Exclude an edge exactly when the [control-flow rules](#control-flow-and-calls) establish that the operation is unreachable without using the dependency being tested. Keep unresolved edges.

Reject any reachable cycle in these dependencies, even if the call is wrapped in `base`. A predicate or custom expression must not transitively request a draw, trigger `=> random`, read the clock, perform I/O, start a timer or consume a restricted input. Pure helpers and finite loops are allowed when their bodies meet the same restrictions. Reject a dependency whose purity or termination cannot be established. Report the dependency path for a cycle.

A validation uses a temporary read-only view of the candidate. Its use in pure computations, selections and comparisons incurs no user-visible operation on the owner. As a special case of argument passing during validation, a helper may receive this view in place of a by-value transfer only if its use is proven non-consuming and non-escaping, transitively. The parameter must accept the view unchanged, without correction or new restrictions. Do not store a borrowed reference, capture it, transfer it or return it from a helper. A custom correction can supply a computed payload to the enclosing check while retaining the input limits. A failed predicate evaluation is an error, distinct from a predicate returning false.

```text
type Small is int[0..9] {
    overflow => base(Small(value));
};
// error, Small's overflow action re-enters itself

type A is int[0..9] {
    overflow => base(B(value));
};
type B is int[0..9] {
    overflow => base(A(value));
};
// error, A reaches B and B reaches A
```

The built-in `evolve` action uses the bounded [variant traversal](#update-order) instead. A pair of forward and reverse transitions is legal. Calling a constructor recursively from a custom action is still subject to the cycle check.

## Sets and sampling

### Set operations

**Core.** Set operations compare underlying values from compatible domains. For arrays and records, require [matching component types](#writes-of-completed-aggregates) and retain those types in the result. Outer names and outer constraints may differ. Set operations do not implicitly convert one named variable to another. An ordinary named set declaration has its own name and strict policy unless it declares a policy of its own. See [lifetimes of set results](#lifetimes-of-set-results) for the distinction between new values and converted inputs. `T::size` is an untagged `int`. The extrema have type `T` when supported.

```text
type A is int[1..10];
type B is int[5..15];

type Either is A | B;   // 1..15
type Both is A & B;     // 5..10
type OnlyA is A \ B;    // 1..4

let count: int = Either::size;    // 15
let smallest: Both = Both::min;   // 5
let largest: OnlyA = OnlyA::max;  // 4
```

Intersection (`&`) and difference (`\`) bind more tightly than union (`|`). Equal-precedence operators associate to the left. Parentheses override grouping. The set of a type is independent of its boundary policy.

An ordinary inline set expression with a set operator produces an unnamed type with a strict policy. All integer widths share a mathematical domain. Retain a common primitive width if identical, otherwise use `int`. Keep the exact value set, including each operand's width limits. For other scalars require the same underlying primitive or defining enum. For aggregates use the invariant shape specified above. Parentheses preserve identity when there is no set operator. A named declaration over a single operand has its own identity as usual.

Membership in a union, intersection or difference is respectively disjunction, conjunction or left membership and negated right membership. Test operands left to right with short-circuiting, using one candidate observation for the entire test. A failure during an evaluated check propagates. A simplification must preserve such failures. Distinguish an ordinary union from a [transition family](#type-transitions) before simplifying it.

#### Lifetimes of set results

When the lifetime extension is enabled, an ordinary union, intersection or difference combines **value sets only**. No operand contributes its outer `@uses`, `@writes` or `@expires` attributes to the result type. The result receives only its own declared outer restrictions. An inline set expression such as the element type in `array<A | B>` has none. This holds even for a value that belongs to several operands, a difference that retains values from just one operand, or an expression such as `A | A`. Determine this from the type expression before set simplification. Parentheses alone do not create a set operation.

- Constructing a fresh value from an unrestricted literal, drawing it, enumerating it or obtaining an extremum creates no operand limits. Apply the result type's own restrictions. Declared field and element types still govern their components.
- Converting an existing input retains its actual limits, including shared counters, absolute deadlines and nested restrictions. Apply any destination limits in addition. A conversion cannot replenish an allowance or cancel a timer. Nominal compatibility still applies.
- A single named source such as `type Copy is A;` keeps its inherited restrictions. An explicitly declared family follows [family lifetime limits](#family-lifetime-limits) instead.

```text
type A is int[0..1] @uses(1);
type B is int[1..2] @uses(2);
type U is A | B;
type Limited is A | B @uses(1);

let fresh: U = 1;
print(fresh, fresh);               // 1 1, no inherited use limit
let limited: Limited = 1;
print(limited);                    // 1
print(limited);                    // error, Limited permits one read

let source: B = 1;
print(source);                     // 1, one read remains
let converted: U = U(base(source));   // moves the remaining allowance
print(converted);                  // 1
print(converted);                  // error, the original limit still applies
```

#### Signed zero in set expressions

Before forming a union, intersection or difference, the checker must prove that membership in **each operand** is unchanged when either sign of a floating-point zero is replaced with the other. Check both operands before simplifying the expression, even for equal or disjoint sets. The rule covers aliases, predicates and their helpers, including zeros in fields and array elements. Each zero component can change sign independently. Types with no possible zero component satisfy this requirement automatically.

Use the [domain evidence rules](#domain-evidence) for each operand. If the proof fails or is unavailable, reject the set expression at compile time and identify the operand. The check applies to the type operators `|`, `&` and `\`. A standalone predicate still inspects the original representation. Neither ordinary membership nor arithmetic normalizes the input.

```text
type Z is float[-0.0..0.0];
type Neg is Z where 1.0 / value < 0.0;
type Pos is Z where 1.0 / value > 0.0;
type Both is Neg & Pos;                 // error, both operands distinguish zero signs
type Rest is Z \ Neg;                   // error, Neg distinguishes zero signs
type Same is Z & float[0.0..1.0];       // accepted, size 1
print(-0.0 in Neg);                    // true
print(0.0 in Neg);                     // false
```

#### Domain evidence

Use the following closed list of evidence rules wherever a static obligation asks about membership, containment, disjointness, finiteness, an attainable endpoint or a comparison capability. Apply them to the declared domain after clipping to primitive limits. Apply the same rules to flow domains when a check calls for them. A *finite cover* is a finite collection containing every candidate that the rule requires testing. It may include candidates later removed by a constraint.

1. Use exact scalar ranges, points, strides and their Boolean set combinations. For integers, partition at interval endpoints and use residue classes modulo the least common multiple of the positive strides on each piece, including unbounded pieces. Split out the endpoints themselves. For rationals, split at all bounds into points and open intervals. For floats, booleans, enums and characters the representation domain is finite. Keep the two zero representations until the operation's zero rule applies. Intersect explicit facts and positive guards, and subtract negative guard facts. Empty pieces contribute nothing.
2. A finite scalar domain covers itself. For a predicate use the underlying cover. Use the intersection of inherited and additional bounds when determining a cover, even across several refinements. For explicit string point alternatives use the listed words. A lexicographic range alone gives no length bound. A finite upper bound on scalar length or UTF-8 byte count bounds string length. For an array use every allowed length up to its finite upper bound and the component cover. Absent an explicit length limit, a proven empty element domain allows only length zero. A uniqueness constraint and a finite element cover also bound length by the number of distinct elements. Length zero needs no element. For records take the product of the field covers. An empty component rules out every product requiring that component. Use length and byte bounds to bound candidate generation. They do not authorize skipping a prior failing check. No bound follows from a pattern, helper or arbitrary predicate alone.
3. For a union combine covers of both operands. For an intersection use the left cover if present, otherwise the right. For a difference use the left cover. Apply exact scalar set algebra first where available. For a family combine member covers. Deduplicate the cover before filtering, retaining distinguishable zero signs. Visit it in the specified enumeration order, with NaN last when testing applicability. For an operation requiring the filtered set, test the original domain on each candidate in [membership order](#membership-and-narrowing), including any required pure helper. For a given candidate never force a check skipped by the language rules. A failing required evaluation stops the operation. Do not silently skip that candidate.
4. A domain entails itself and its inherited constraints. A known positive or negative membership test for the unchanged value settles the same test. Match declarations by identity and anonymous constraints by their normalized [component descriptors](#writes-of-completed-aggregates). For products and named conditions, prove each required component and condition independently. Use exact lengths, byte counts and component facts, then identity of inherited conditions. For a finite candidate cover test the remaining obligations on every admitted candidate. Outside a finite cover use only the scalar algebra, declared guarantees, shape and guard rules above. In particular, there is no search for arbitrary implications between predicates.
5. For a filtered finite cover, count the distinct admitted values and compute attainable extrema by the required ordering. For scalar ranges without opaque predicates, use exact endpoints and attainability even on infinite domains. A nonempty unbounded integer residue class, a nondegenerate rational interval or an unrestricted infinite primitive proves infinitude. Do not infer infinitude of a filtered domain from its cover. A cover determines which candidates to test, never permission to reorder or omit an error-producing membership operation. Use the rules for the property at issue. Proving a domain infinite, for example, precludes iteration but need not preclude a minimum. When the rules establish neither the required property nor its negation, the result is `MissingEvidence`. When they establish that the operation is inapplicable, the result is `InvalidDomain`.

Structural comparison requirements still apply. For the signed-zero obligation, a domain with no floating component, no possible zero, or only sign-insensitive primitive range and structural checks needs no enumeration. Otherwise use its finite cover before predicate filtering, closing it under independent zero-sign changes in all components. Compare membership outcomes for each such pair. A mismatch is `InvalidDomain`, an evaluated check failure propagates, and absence of a required cover is `MissingEvidence`. A standalone domain uses the distinct canonical representative rule only when the requested operation requires it.

These are mathematical operations. An implementation can use interval algebra, symbolic counting or another equivalent algorithm. A budget exhausted while computing a required result is [incomplete](#conformance-and-limits), even if a smaller cover or a shorter loop would have fit.

#### Supported operations

| Operation | Requirement |
| --- | --- |
| `x in T` | Membership is decidable for this value. |
| `T::min` and `T::max` | The domain has `Ord` and the reference rules establish the requested attainable extremum. |
| `T::size` | The reference rules establish exact finite cardinality. |
| `for (x in T)` | The reference rules establish a finite enumeration of distinct admissible values. |
| `?T` | The reference rules establish a nonempty finite domain with the specified distribution. |

Membership on one input can succeed even when generation or counting is unavailable. Apply [domain evidence](#domain-evidence) to each operation separately. In particular, `?int` has no uniform distribution over all integers. A bounded [rational interval](#rational-constraints) need not be finite. An empty set has size zero, yields zero iterations and cannot be sampled. Check the eligibility of `T` before considering the count in `n?T`. For eligible `T`, `0?T` produces an empty `array<T>` without drawing a value. Both `0?int` and a zero-count draw from an empty set are invalid. For floating-point domains apply the [signed-zero rule](#equality-and-ordering) before assigning probabilities or counting distinct values.

For a nonempty domain, size, iteration and sampling require `Eq` on the admitted domain, recursively for aggregates. In particular, exclude NaN before using these operations on a nonempty floating-point domain. Determine applicability after filtering the domain. Use the empty-set results above whenever emptiness is established. If an evaluated predicate fails while determining the set, propagate the failure. Never count a failed evaluation as a negative membership result. `T::size` constructs no instance and needs no valid canonical representative. An extremum, iteration value or draw constructs a fresh valid value with all applicable restrictions, including component limits.

```text
type FloatZero is float[-0.0..0.0];

print(FloatZero::size);                 // 1
print(1.0 / base(?FloatZero) > 0.0);    // true, the draw yields positive zero
print(1.0 / -0.0 < 0.0);           // true, arithmetic preserves the sign
```

Reject a loop at compile time if the domain is infinite or its finiteness cannot be established. For example, `for (x in int[1..]) { print(x); }` is invalid even though the sequence has a first element. Each iteration binds an immutable value of the iterated type. Iteration constructs each value when its iteration starts. Enumerate numeric domains by increasing value, characters by scalar order, booleans false first and enums in definition order. Enumerate strings and arrays by length first, then lexicographically at equal length. Compare records for enumeration by the tuple of their fields in ASCII field-name order. Use these enumeration orders recursively for components. Filter out inadmissible values without changing order. Enumeration order grants no `Ord` capability. In particular, string extrema use scalar lexicographic order independent of iteration order.

```text
type SmallOdd is int[1..5 step 2];

for (n in SmallOdd) {
    print(n);   // 1, 3 and 5 on separate lines
}
```

### Drawing values

```text
type Dice is int[1..6];
type Digit is char['0'..'9'];
type PIN is string[len: 4, chars: Digit];

let face: Dice = ?Dice;              // one Dice
let rolls: array<Dice> = 3?Dice;     // three independent draws, in order
let bit: bool = ?bool;               // false or true
let pin: PIN = ?PIN;                 // one of 10000 strings, including "0000"
```

Each evaluation of `?T` makes a fresh draw. Reusing a binding reuses the result. `n?T` with a nonnegative integer literal `n` produces an array of length `n`, sampling with replacement. By default, each distinct admissible value is equally likely. Overlapping alternatives do not give shared values extra weight.

```text
type HamChar is char['ハ' | 'ム'];
type HamWord is string[len: 2..4, chars: HamChar];

print(HamWord::size);  // 28
let word: HamWord = ?HamWord;
```

There are 4 words of length 2, 8 of length 3 and 16 of length 4. Each word has probability 1/28. Drawing the length uniformly first would give the wrong distribution. This rule also applies to admissible arrays and records with constraints spanning multiple elements or fields.

A record can be drawn as a single value. Using `HamWord` from the previous block, this type admits 28 × 100 × 20 × 20 = 1,120,000 distinct records.

```text
type Character is struct {
    name: HamWord;
    hp: int[1..100];
    attack: int[1..20];
    defense: int[1..20];
};

let player: Character = ?Character;
```

### Weighted enums

```text
type Rarity is enum {
    Normal    @weight(70),
    Rare      @weight(25),
    Legendary @weight(5)
};
```

A weight is a positive integer constant. An omitted weight is 1. The probability of a variant is its weight divided by the sum of all variant weights. `Rarity::size` is 3 and `?Rarity` yields `Rarity.Legendary` with probability 1/20. Weights affect direct enum sampling. They do not multiply the number of elements in a set.

For every direct draw whose underlying domain is an enum, including `random` replacement, normalize the weights of the admitted variants only. A repeated draw uses this distribution independently for each element. Drawing an aggregate as one value remains uniform over its distinct admissible values even if a component is a weighted enum. Weights never affect enumeration, membership or comparison.

### Fields and type metadata

Field and variant lookup use `.`, while type metadata uses `::`. These namespaces are disjoint.

```text
type Box is struct { value: int; };
type Status is enum { min, max, size };

let box: Box = { value: 10 };
let item: int = box.value;                          // integer field, 10
let record: struct { value: int; } = base(box);    // underlying record
let variant: Status = Status.size;                 // enum variant
let count: int = Status::size;                     // 3
```

## Extensions

Implementations declare which extensions they support. For each enabled extension, the rules below specify its observable behavior and its interactions with the core and other enabled extensions.

### Exact probability

`odds { ... }` returns a `rational`. After zero or more semicolon-terminated `let` bindings, exactly one `bool` expression supplies the event. It has no trailing semicolon. An empty body, a `return` or a binding without a final event is invalid. Each possible outcome contributes its probability exactly once when that expression is true. For independent draws, multiply their individual probabilities along each path and sum the weights of successful paths. The [output rule](#exact-rational-output) applies to the resulting ratio.

```text
type Dice is int[1..6];

let two: rational = odds { ?Dice + ?Dice == 7 };  // 6/36 = 1/6
let one: rational = odds { ?int[2..12] == 7 };    // 1/11
let reused: rational = odds {
    let x: Dice = ?Dice;
    x + x == 7
};                                      // 0
```

Each comparison uses a quantity with minimum 2 and maximum 12. The third quantity takes only even values. In the [word example](#drawing-values), `odds { ?HamWord == "ハムハム" }` is 1/28.

An `odds` block must have a finite, terminating evaluation with known probabilities. Its only random choices are explicit draws inside the block. Each local typed `let` is evaluated once per path and may bind a modeled draw. A mutable binding is invalid. Do not consume live random draws. Short-circuiting skips a draw on paths where its operand is not evaluated.

The block's `let` bindings follow ordinary scope rules. A helper must be pure, terminating and deterministic. It cannot hide a draw or a mutable binding. Treat nested `odds` as a separate calculation under the same capture restrictions. An enclosing modeled draw cannot be captured by an inner calculation. Distinct draw occurrences are independent even when they use the same type. A member's declared weight affects only the direct enum draws specified under [weighted enums](#weighted-enums).

An outside value may be captured only if it is an immutable compile-time constant. An eligible enclosing `let` initializer must pass the [constant binding rule](#minimum-static-checks). Reject runtime parameters, mutable bindings, restricted values and outside draws, including through aliases or helper calls. An external draw is never resampled or treated as an observed runtime constant. Helper calls may not hide additional randomness or effects. Implicit draws through `=> random` are invalid in this block. A validated `respawn` constant introduces no draw. Apply the usual destination rule on each path.

```text
type Dice is int[1..6];
let target: int = 1;
let d: Dice = ?Dice;
let exact: rational = odds { ?Dice == target };  // 1/6
let invalid: rational = odds { d == 1 };         // error, runtime capture
```

Inside `odds`, reject any operation that constructs or uses a value with `@expires`, including a local value. Check local bindings, draws, nested fields and elements, conversions and helper calls transitively. The calculation must never depend on elapsed time. Static metadata such as `Timed::size` does not construct a value. An extremum such as `Timed::min` constructs a timed instance and is invalid here.

For local values with deterministic limits such as `@uses` and `@writes`, apply the ordinary [lifetime rules](#reads-moves-and-writes) separately on each path. At a branch, each path starts with the remaining allowances at that point, preserving sharing within the path. An operation on one path cannot spend another path's allowance. Skipped operands cost nothing. These rules do not permit restricted captures or mutable bindings.

```text
type Timed is int[0..1] @expires(1s);
type Once is int[0..1] @uses(1);

let invalid: rational = odds {
    let x: Timed = ?Timed;
    x == 1
};                                 // error, a draw would start a timer

let p: rational = odds {
    let x: Once = ?Once;
    ?bool && x == 1
};                                 // 1/4, at most one read per path

let exhausted: rational = odds {
    let x: Once = ?Once;
    x == 0 || x == 1
};                                 // error, a second read when x is 1
```

The compiler must produce an exact result or issue a diagnostic. Reject the block if any positive-probability path fails or lacks a boolean result. Never discard a failing path or substitute a simulation.

### Value lifetimes

```text
type HeartRate is int[30..250] @expires(3s);
type Ticket is string @uses(1);
type Counter is int[0..100] @writes(3);

let ticket: Ticket = "A12";
print(ticket);  // A12
print(ticket);  // error, the single permitted read has been consumed
```

| Attribute | Required behavior |
| --- | --- |
| `@expires(d)` | A positive duration starts at construction. A read or write at or after the deadline fails. |
| `@uses(n)` | Permit `n` successful reads. The next read fails. |
| `@writes(n)` | Permit `n` successful writes after initialization. This does not make a `let` binding mutable. |
| `@immortal` | Declare no new outer limit. Explicit use excludes the three limits above on the same declaration. |

Durations such as `3s` and `30min` use a monotonic clock. Counts are nonnegative integer constants. New restrictions may shorten an existing lifetime. They cannot lengthen it. An explicit `@immortal` cannot cancel an inherited restriction.

Omitting attributes adds no limits. Multiple inherited and incoming restrictions apply together. An explicit `@immortal` on a declaration inheriting an outer restriction is invalid. An unrestricted outer type can still have restricted components.

For each new value path, activate each limit declared for that path at successful construction unless its activation already accompanies the value. Identify a limit by its declaration, kind and activation instance. Combining independent values preserves every distinct activation, even of one declaration. Passing through the same declaration does not install a second instance on an already covered path. Keep its spent allowance and original deadline. A fresh component or independent construction starts its own instance. For family values also apply [family lifetime limits](#family-lifetime-limits).

The following three sections define separate parts of the abstract machine. For a binding `b`, its declaration fixes its type and mutability. Its state determines whether it contains a usable value. Ownership identifies where that value resides. Permissions decide which operations may proceed. Implementations may represent these facts differently if they preserve the specified results, diagnostics and effects.

#### Binding states

For each binding in scope, `state(b)` is exactly one of `Live`, `Moved`, `Expired` or `Dead`. A successful declaration initializes the binding as `Live`. A failed initializer introduces no binding. A binding's declared type and mutability survive all transitions.

| Prior state | Event | Next state | Effect on the binding |
| --- | --- | --- | --- |
| `Live` | Read, borrow or copy | `Live` | Keep the payload, even after the last permitted read |
| `Live` | Move the whole owned value out | `Moved` | Vacate the binding and discard its payload facts |
| `Live` | Successful replacement | `Live` | Store the replacement and its updated limits |
| `Live` | Reach the effective deadline | `Expired` | Block all further value operations |
| `Live` | Successful `die` | `Dead` | Remove the payload permanently |
| `Moved` | Successful plain `=` to a `let mut` binding | `Live` | Initialize a new value of the original declared type |

The table lists successful transitions. All other attempts to access or update a binding are invalid. Dropping a binding at scope exit is always allowed. Evaluate expiry before any operation requiring a live value and again at commit. Expiry takes precedence whenever `now >= deadline`. A moved binding has no deadline. The transferred value retains it. Neither zero reads nor zero writes changes the state. An `Expired` or `Dead` binding cannot be revived.

For `b = e;`, select initialization or replacement from the state on entry to the assignment. A moved `let mut` binding accepts plain `=` only. Use the declared type as the destination, with no old payload, flow proof, family tag, deadline or counters. Apply ordinary initialization checks and all incoming limits. Failure leaves it `Moved`. A moved immutable `let` cannot be reassigned. Compound assignment always requires a live old value.

At a control-flow join, retain the states of all reachable predecessors as [separate alternatives](#control-flow-and-calls). Use the entry state for an empty loop and the actual finite sequence of ranks for a nonempty loop. Reject an operation if its structural preconditions fail on any possible incoming path. For example, a read after a conditional move is invalid. Plain `=` on a `let mut` binding that may be `Live` or `Moved` must be valid under both rules. On success both paths yield `Live`, with their respective limits. Time and counter checks follow [operation permissions](#operation-permissions).

```text
type Ticket is string @uses(1);

let mut t: Ticket = "A";
let first: Ticket = t;           // t is Moved
t = "B";                         // t is Live with a fresh Ticket
print(t, first);                 // B A, one read of each value
print(t);                        // error, t is Live with zero reads
```

#### Value ownership

For each owned value occurrence `v`, `owner(v)` is exactly one location until that occurrence is released. A location is a binding, a component of an owned aggregate or a temporary during evaluation. Following component owners leads to a single root. Equal payloads can occupy different locations. A `Live` binding owns a root, an `Expired` binding retains an inaccessible root until release, and `Moved` and `Dead` bindings own none.

- A **transfer** of a whole restricted binding moves its value to a receiving location. This includes an ordinary by-value argument, a local initializer, an assignment source, a return, an aggregate component and a representation-only conversion such as `base`. The transfer vacates the source immediately. It transfers all nested limits and tag history. A move from a temporary consumes the temporary. A move to a pending destination first transfers ownership to a temporary. If the write fails, release that temporary without restoring the source.
- Restriction is a property of the actual value. A finite deadline or any counter, including an exhausted or inherited one anywhere in an aggregate, makes the value restricted. Determine this before adding destination limits. An unrestricted whole binding supplies an independent copy and stays `Live`. If restriction depends on the path, track both possible effects. This includes parameters whose callers may pass restricted data through an unnamed type. The checker must account for all reachable input restrictions, either per call or by a conservative summary. An unnamed parameter alone cannot establish that copying is safe.
- A **borrow** gives temporary access through the owner. It creates no owner or allowance. A borrowed value cannot be moved out. The owner cannot be replaced, moved or invalidated during that borrow. The implicit borrow for validation ends before commit.
- A **selection** or computation produces a distinct result occurrence. It never vacates a component. The result can share counter identities with its inputs. Sharing a counter does not share ownership of a payload. Dropping one owner cannot reset or invalidate a counter used by another.

The target of an assignment remains reserved during evaluation of its candidate. Reading it is legal subject to its permissions. Reject any candidate that can move the target itself, including through a by-value call. For a restricted `x`, neither `x = x;` nor `x = base(x);` can bypass a replacement check by vacating `x` mid-assignment. A move completed by an earlier statement permits the reinitialization described above.

#### Operation permissions

Let `R(p)` and `W(p)` be the sets of read and write counter identities attached to a value path `p`, including its enclosing aggregates. The root is also a path. For a set of counters `C`, define `available(C)` to mean that every counter has a positive remaining count. The empty set passes. A charge subtracts one from each distinct counter in the set. Equal numeric counts do not imply shared identity.

All operations require type correctness and the applicable [ownership rules](#value-ownership). Use the requirements of the applicable row together. In particular, a permission cannot authorize access to an invalid binding.

| Operation | State and ownership requirement | Additional permission and effect |
| --- | --- | --- |
| Read or observe | Live source, directly or through a valid borrow | Require and charge the outstanding read counters for this occurrence under [observation rules](#ownership-and-observation-of-aggregates) |
| Move | Live whole owner, no outstanding borrow | No read or write charge, transfer even exhausted limits |
| Borrow | Live accessible source | No charge on creation, later operations use the owner's limits |
| Initialize | New binding, or plain `=` to a moved `let mut` binding | No outgoing write charge, validate the incoming value and establish its limits |
| Replace or invalidate | Live mutable owner, no outstanding borrow at commit | Require and charge the entire outgoing write set using [atomic replacement](#atomic-replacement) |
| Compound assignment | Live mutable owner | Read the target first, then apply the replacement or invalidation rule once |

For an observation `o`, let `P(o)` contain the observed paths and let `paid(o,p)` contain the read identities already charged for that part of the same temporary. The required set is the union of `R(p) \ paid(o,p)` over `p` in `P(o)`. Here `\` denotes set difference. Require `available` for the entire set before charging it. Determine paths and prior charges using the [observation rules](#ownership-and-observation-of-aggregates).

A zero read count denies another read, while a zero write count denies another write. A plain replacement does not require a read of the old payload. It cannot replenish exhausted limits on a retained path. A write allowance never grants mutability to a `let`. A statically established violation requires a compile-time diagnostic. Check unresolved deadlines and counts at runtime before the operation takes effect. If the operation fails, retain any effects already completed in evaluating its operands.

#### Deadlines on derived values

A deadline is an absolute instant. Data derived through arithmetic, comparison, conversion, aggregation, field extraction, indexing or a function result inherits the earliest deadline among the data inputs used to compute it. For [indexing](#index-permissions), include every evaluated index as well as the selected path. An input with no deadline contributes no bound. A destination with `@expires(d)` contributes a deadline of `construction_time + d`. Take the minimum of the live destination's existing deadline, this new deadline and every input deadline that applies. Reassignment, a boundary action, a change of variant and `base` must never restart a running timer. A fresh independent measurement constructs a new value. For the first activation of a member's deadline, see [family lifetime limits](#family-lifetime-limits).

Use construction commit as the start instant. The effective deadline of an aggregate includes every nested deadline. Reading any component checks that effective deadline and carries it to the selection. Store each path's own deadline separately from the aggregate minimum. On replacement retain the old root's effective deadline even if a component disappears. Timers cannot be reset by shrinking and regrowing an array.

```text
type HeartRate is int[30..250] @expires(3s);

let first: HeartRate = 80;         // constructed at t = 0s
let second: HeartRate = 90;        // constructed at t = 1s
let saved: HeartRate = first + 0;             // expires at t = 3s
let mean: HeartRate = (first + second) / 2;   // expires at t = 3s
```

The times are illustrative. Even a binding holding `base(mean)` in an explicitly declared compatible type must carry the same deadline. A further computation can use the value only while it remains live. A condition is checked when evaluated. Taking a branch does not attach the condition's deadline to independent constants in that branch.

#### Reads, moves and writes

Use [binding states](#binding-states), [value ownership](#value-ownership) and [operation permissions](#operation-permissions) together. The following table specifies when each expression requests a read or transfer. Count effects independently of compiler optimizations.

| Operation | Effect on `@uses` |
| --- | --- |
| Explicit `x in T` | Consume one read of the candidate. This includes singleton tests and failed tests. |
| Internal validation of a candidate | No extra read. This includes predicates and checks on a typed write. |
| `typeof(x)` on a family value | Observe the finalized operand once under the [observation rules](#ownership-and-observation-of-aggregates), including limits first activated on the resulting tag. |
| Metadata query, including `T::size` | No read of a source binding. A returned extremum has its own limits. |
| Comparison, arithmetic, logical operation, condition or output | One read per evaluated operand occurrence. `x + x` needs two reads. |
| Select a field, array element or string scalar | One read of the selected path including each enclosing aggregate. Each [index operand](#index-permissions) has its own read, separate from that path. |
| Supply a whole binding to a by-value destination | Move a restricted value or copy an unrestricted one, without consuming a read. |
| Borrow a binding | Creating the borrow consumes no read. Reads through it count against the owner. |
| `base(x)` or a conversion that only changes representation | Apply the whole-binding transfer rule, or preserve the limits and reads of a selection or computed argument. |
| Compound assignment | One read of the target plus reads of the right side. Charge a write only on success. |

Count a read when the operand is evaluated. A transfer alone performs no read. For example, `print(record.item)` consumes one read of that path, and `print(x + 1)` reads `x` once. Likewise, `if (x in T)` reads `x` once for membership. Branching on the resulting temporary does not reread `x`. A temporary carries forward reads already performed for its result, as specified under [aggregate observation](#ownership-and-observation-of-aggregates). The output primitive observes a value without taking ownership. Except for a [validation view](#termination-of-constraint-checks), a by-value function call moves a restricted argument supplied as a whole binding. For a selected field or element, the selection rules below apply first.

Every operation requiring a live value first checks liveness and the permissions specific to that operation. The last successful read may finish. Storing its result is part of that read. Any later access that requires the exhausted counter fails. An explicit membership test consumes its read even when used as a guard, and narrowing does not replenish a counter. Compiler-inserted checks may inspect the candidate without charging the user a second time. The evaluator lends the candidate to its predicate only for validation. Nested comparisons and membership checks on that borrowed candidate cost no additional reads. A predicate cannot retain it or pass it to a consuming operation. The same restrictions apply during a custom correction. A type query on a binding outside `Live` is an error.

A computed result that retains restricted payload data shares the remaining read and write limits of its inputs. Aggregates keep these limits on the corresponding paths as described [below](#ownership-and-observation-of-aggregates). For example, `x + 0` charges one read of `x` and cannot create an independent allowance. Each subsequent read charges each distinct inherited counter once per operand occurrence. Terminal observations such as boolean tests and output charge only the reads still required for their operands. The unnamed result of a comparison, membership test or active-variant query carries any applicable deadline but inherits neither read nor write counters from the observed operands. For arithmetic and logical payloads combine the limits of every evaluated data operand, even if an optimization could remove one. Boolean payload operations such as `!` preserve restrictions like other value-producing operators.

An internal predicate or action may inspect its [validation view](#termination-of-constraint-checks) even when a candidate has no remaining reads. This exception never authorizes an explicit observation of a stored value. Whole-value constructors, including the integer-to-rational conversion, receive their arguments by value. An explicit `base` inside an observation still transfers its argument first.

A direct move requires a whole binding, possibly parenthesized. Reading a field or indexed element never moves part of its container. This rule applies even when the selection initializes a binding, supplies a by-value argument or provides a return value. The selected payload retains the remaining counters on the path. Reading it later cannot obtain a new allowance. A chain of selections counts as one path. Each index has its own operand occurrence.

#### Index permissions

Follow [index evaluation](#index-evaluation) for arrays and strings, including a selection used as an argument, return value or part of another index. Apply the following rules even if the position is known at compile time.

- Each index is an independent observation under [operation permissions](#operation-permissions). Require a live value and charge its outstanding reads before testing bounds. Moving `i` through `base(i)` preserves its limits and consumes no read. Using that result as a position still requires one. If computing the index already read a source, do not charge that same temporary twice.
- The final path is a separate observation. Deduplicate counter identities within each occurrence only. If an index and the selected path both require the same counter, each charges it once. An earlier index read cannot satisfy a later index read or a path read. If the path check fails, retain earlier index charges. Direct output of the selected temporary adds no second path read.
- Check the receiver before starting each index. At each bounds check and before the final path read, require the receiver and all index results evaluated so far to remain unexpired. The selection inherits the earliest deadline of the receiver, the selected path and all indices evaluated along it. A later index cannot extend a previous deadline. If a deadline is reached before the path read, stop without charging the path. The selected payload keeps its path counters. Counters belonging only to the indices govern their respective reads and do not transfer to the payload.
- A skipped selection performs no runtime reads or transfers. The existing exception for [internal validation](#reads-moves-and-writes) applies to the borrowed candidate only. It grants no free read of an independent index.

```text
type Blocked is int[0..1] @uses(0);
type TimedIndex is int[0..1] @expires(1s);
type Shared is int[0..1] @uses(3);

let i: Blocked = Blocked(1);
print([0, 1][base(i)]);             // error, moving i did not authorize a read

let j: TimedIndex = TimedIndex(1);  // constructed at t = 0
let picked: char = "Aハ"[base(j)];  // before t = 1s, selects ハ
print(picked);                     // succeeds only before t = 1s

let k: Shared = Shared(0);
let xs: array<Shared> = [k + 0];   // two shared reads remain
print(xs[base(k)]);                // 0, one index read and one path read
print(xs[0]);                      // error, shared counter exhausted
```

```text
type Ticket is string @uses(1);
type Envelope is struct { ticket: Ticket; };
let envelope: Envelope = { ticket: "A12" };
let t: Ticket = envelope.ticket;  // one read, no partial move
print(t);                 // error, the shared counter is exhausted
```

An immediate `print(envelope.ticket)` on a fresh envelope succeeds once. In contrast, `let other: Envelope = envelope;` transfers the entire binding without a read. The source becomes unavailable. The same distinction applies when passing a value to a function.

#### Returning values

Evaluate the return expression once and check it against the declared result type. Returning a whole owned binding with lifetime restrictions, including a parameter or a parenthesized binding, transfers ownership to the caller without a read. Move the entire payload, including nested restrictions and any active tag. The return and the caller's receipt of the result grant no new allowance. Apply any additional destination restrictions without extending existing limits.

Returning a field or indexed element reads the selected path. Returning a computed expression accounts for the reads in that expression. Returning the result itself adds no read. A direct caller observing a temporary result follows the [same rules](#ownership-and-observation-of-aggregates) as for any other temporary.

```text
type Pass is int @uses(1);
type BoxedPass is struct { item: Pass; };

fn identity(x: Pass) -> Pass { return (x); }
fn derive(x: Pass) -> Pass { return x + 0; }
fn select(box: BoxedPass) -> Pass { return box.item; }

fn main() {
    let a: Pass = identity(Pass(7));
    print(a);                      // 7, the return moved the allowance
    let b: Pass = derive(Pass(8));
    print(b);                      // error, derive spent the inherited read
    let c: Pass = select({ item: 9 });
    print(c);                      // error, selection spent the inherited read
}
```

Consider the two failing reads independently. A declared destination applies its type and policy to the initializer, but retains any depleted allowance inherited from the candidate. Neither binding restores the read already spent in the function.

#### Ownership and observation of aggregates

Placing a whole owned binding with lifetime restrictions into a record field or array element moves it, including its nested limits. The source becomes unavailable as soon as that component is moved. Evaluate components in source order. When used as a source, a selected component such as `e.ticket` still follows the path read rule. A literal that is tested directly by `in` performs no such moves because it constructs no aggregate. Evaluate its stored components as reads, once per occurrence. Explicit operations within those expressions, including `base` and calls, still have their ordinary ownership effects. Only the target constraint checks may short-circuit after the [complete observation](#membership-and-narrowing).

Keep each component's counters on that component. An aggregate's own counters apply to every path through it. Selecting a component charges the selected path without charging its siblings. The [earliest deadline rule](#deadlines-on-derived-values) still applies to the aggregate. Replacing the entire value checks [all outgoing paths](#atomic-replacement).

A whole observation of a stored or temporary aggregate by output, comparison or explicit membership covers its enclosing path and all fields or elements recursively. Reading a selected subaggregate as a whole has the same effect. An intermediate selection in a longer path only traverses the path. A comparison or membership test observes the whole operand even if a prefix decides the result. [Direct literal membership](#aggregate-literals-in-membership-tests) still evaluates the components separately without constructing an aggregate.

Apply the following rules to each evaluated operand occurrence, including scalar values. They govern read counters only. Deadlines still apply at every required liveness check.

1. Identify the counters on every observed path. Include restrictions introduced by construction or a return type. A move preserves the counters without consuming a read.
2. For each path, omit charges already made for that part of the same temporary result. For example, `x + 0` has read `x`, while `[x]` has only moved it. Track this distinction through parentheses, conversions, nested literals and returns. A read of one component does not cover a separate moved component, even if both share a counter.
3. Collect the remaining counters across the observed paths. Check all for availability before charging each distinct counter once. Keep reads already performed while evaluating the operand. Internal validation costs no reads.

This accounting lasts only through the immediate evaluation. Storing the result in a local binding or a parameter ends it, so a subsequent access must check the remaining allowance. It never carries between separate operand occurrences. Both `a == a` and `print(a, a)` observe `a` twice. A freshly constructed value with `@uses(0)` cannot be observed even as a temporary.

```text
type N is int @uses(2);
let x: N = 1;
let y: N = x + 0;                  // one shared read remains
print([x]);                        // moves x, then consumes the remaining read
print(y);                          // error, the shared counter is exhausted
```

With fresh bindings after the same initialization, `print([x + 0])` also succeeds once. The addition consumes the last read and printing the temporary array does not repeat it. In contrast, binding `let a: array<N> = [x + 0];` and then calling `print(a)` requires another read and fails.

```text
type Ticket is string @uses(1);
type Pair is struct {
    left: Ticket;
    right: Ticket;
};

let t: Ticket = "A12";
let tickets: array<Ticket> = [t];    // moves t
print(tickets[0]);                  // A12
print(t);                           // error, moved

let p: Pair = { left: "A", right: "B" };
print(p.left);                      // A
print(p.right);                     // B, independent counter

let q: Pair = { left: "C", right: "D" };
print(q);                           // consumes both field allowances
print(q.left);                      // error, already consumed
```

#### Reassignment and exhaustion

Initialization costs no write. A successful replacement preserves existing limits and applies any incoming limits. An exhausted counter stays exhausted. A failed assignment consumes no destination write and does not refund completed reads. The second `print` in the ticket example is a statically known violation.

```text
type Ticket is string @uses(1);

let ticket: Ticket = "A12";
if (ticket in Ticket) {
    print(ticket);  // error, the explicit test consumed the last read
}
```

By contrast, initializing `let ticket: Ticket = "A12";` checks the declared type internally. A single `print(ticket)` immediately after initialization is valid. For a check followed by a read, allocate at least two uses.

The tag can identify the entire payload when each member has a singleton domain. An active-variant query therefore follows the same accounting as a comparison.

```text
type Zero is int[0] { overflow => evolve(One); };
type One is int[1] { underflow => evolve(Zero); };
family Bit is Zero | One @uses(1);

let b: Bit = ?Bit;
print(Bit::size);   // 2, no read of b
print(typeof(b));   // Zero or One, consumes the one read
print(typeof(b));   // error, second read
```

#### Atomic replacement

For a live destination `b`, let `paths(old)` contain the root of the old value, every record field and every existing array index, recursively. Define `outgoing(b)` as the union of `W(p)` over **all** paths in `paths(old)`. A scalar contributes its root alone. Even a counter shared between the incoming and outgoing values is charged once if it occurs in the old value. A shorter incoming array does not exempt removed elements. An empty old array contributes its own counters. No incoming-only counter is charged for initialization.

1. Evaluate the candidate once in the specified order. Perform all type, shape and boundary checks. Keep the replacement or invalidation pending.
2. Before commit, require a live mutable destination, valid ownership, unexpired inputs still needed for the commit and `available(outgoing(b))`. Check the whole set before decrementing any counter. This step does not read the outgoing payload or consume `@uses`.
3. On success, charge `outgoing(b)` once and commit the entire operation atomically. Even an unchanged payload is a write. For a replacement, retain the old root's limits and the post-charge limits of each surviving path, matched by field name and array index. Combine them with the incoming limits by counter identity and earliest deadline. A path present only in the new value starts with its incoming and declared limits. Release removed paths after charging them. Shared counters remain spent wherever else they are held. For [invalidation](#invalidation-by-die), release the entire old value.
4. On failure, install no replacement or new limits and charge no destination write. Keep the old payload, tag and ownership, or leave a failed reinitialization `Moved`. Time still advances. Completed operand effects, including moves from other bindings, reads and draws, are not rolled back.

For a corrective action replacing an aggregate candidate, retain its root restrictions and match surviving paths exactly as for replacement. A correction is part of construction and never spends a write on the candidate. In particular, a fresh random payload cannot refresh the candidate's exhausted allowances. A removed component is released, and any shared counters remain spent. Only the old live destination contributes outgoing write charges.

```text
type Frozen is int @writes(0);
type Box is struct { item: Frozen; };
type Slot is int @writes(1);

let mut box: Box = { item: 1 };
box = { item: 2 };                // error, item has no writes

let mut row: array<Frozen> = [1, 2];
row = [];                         // error, both outgoing elements count

let mut a: array<Slot> = [1];
a = [2, 3];                      // index 0 spent its write, index 1 is new
a = [4, 5];                      // error at index 0, no write charged at index 1
```

#### Invalidation by `die`

The `die` action invalidates the existing destination. It is a write even though it produces no replacement payload. Only an assignment or compound assignment to a live mutable binding can invalidate it. An initializer, argument, return, component construction, explicit constructor or direct observation has no existing destination to invalidate. If it triggers `die`, the operation fails. In particular, a nested constructor cannot invalidate the enclosing assignment's target.

1. Evaluate the candidate and select the action in the ordinary order. A compound assignment reads the target once. Selecting `die` adds no read.
2. Apply the entire [atomic replacement](#atomic-replacement) check to the old destination, including its nested write counters. A statically known violation is a compile-time error.
3. In that same commit, charge the outgoing write set once, release the payload and set the binding to `Dead`. Do not validate a replacement value, activate another variant or charge a second write. Subsequent access to the dead binding fails. Other bindings sharing a counter observe the spent allowance.

On failure, apply the same no-commit rule as for replacement. Invalidation cannot target a moved binding during reinitialization.

```text
type Locked is int[0..1] { underflow => die; } @writes(0);
type Fuse is int[0..1] { underflow => die; } @writes(1);

let mut locked: Locked = 0;
locked -= 1;               // error, invalidation requires a write

let mut f: Fuse = 0;
f -= 1;                    // invalidates f and consumes its only write
print(f);                  // error, f is invalid

let mut other: Fuse = 0;
other = Fuse(-1);          // error, the constructor has no target to invalidate
```

Kakoi v0.4.0 permits only implicit borrows during evaluation and validation. Shared inspection is permitted while the owner remains live. No syntax creates a stored reference or a mutable borrow. Reject any attempt to let an implicit borrow escape its operation.

### Type transitions

`evolve(T)` forwards the candidate to a different member of a declared family. Only a `family` declaration introduces a new member table. A union at the root of a `type` declaration always forms an ordinary set, even when the operands have transition actions. This extension allows a declared member such as `Egg` to initialize a family binding directly. The stored tag records the active variant. Ordinary unions retain the core set semantics.

```text
type Egg is int[0..9] {
    overflow => evolve(Chicken);
};

type Chicken is int[10..99] {
    underflow => evolve(Egg);
    overflow => evolve(Phoenix);
};

type Phoenix is int[100..999] {
    underflow => evolve(Chicken);
    overflow => clamp;
};

family Pet is Egg | Chicken | Phoenix;

let mut pet: Pet = Egg(0);
pet += 15;
print(typeof(pet));  // Chicken
pet += 100;
print(typeof(pet));  // Phoenix
pet -= 110;
print(typeof(pet));  // Egg
```

The binding's static type remains `Pet`. Here `typeof` returns the active variant's name. Members must have disjoint integer domains and every transition target must belong to the family. A standalone `Egg` binding cannot accept a transition to `Chicken`. The destination determines whether an unfinished member expression can enter a family.

A `family` lists at least two distinct, unrefined names of ordinary integer types. These must have the same primitive integer type and nonempty, pairwise disjoint domains. Here `|` separates member names. The list permits no grouping, refinements or set expressions. Reject nested families as members. The transition graph must be connected when ignoring direction. Only a branch whose action is the built-in `evolve(T)` contributes an edge. Each edge must lead to a different listed member. A target may have no outgoing edges. Reject a type with an `evolve` action unless it participates in a valid family. Declaring only an ordinary union of its members does not meet this requirement. A family may specify a final predicate and lifetime attributes, but no family-level policy. Member policies control routing.

In an ordinary type expression, all set operations, including unions of declared families, combine only the underlying value sets. A type alias of a member is a distinct declaration and cannot stand in for a transition target. An ordinary union never authorizes transitions or member injection. A direct refinement of a family preserves its tag. A `type` declaration based on a single family, such as `type Young is Pet[0..99];`, inherits its existing member table, constraints and limits under a new nominal identity. It cannot declare a policy. Refining a single ordinary member in a new declaration never copies that member's actions.

For membership, size, enumeration, extrema and draws, use the member union filtered by any family constraints. Test member domains in the order listed by `family`, before the family predicate. Membership of an untagged candidate has no starting tag and never routes through actions. Determine the tag of a generated value by unique membership. Ignore the tag in integer comparison after the ordinary name checks. `typeof` accepts only an expression with a family identity. `base` removes the family identity and routing tag while preserving the payload and lifetime history.

### Family arithmetic

A stored family value has an active tag. For integer arithmetic, a family of integer variants counts as a named integer operand. A pending arithmetic result has an **origin**, the tag at the start of the expression. The origin travels with the family identity even when no destination exists yet.

- An operation on one family operand and an unnamed integer inherits the family operand's origin, regardless of operand order. Unary negation preserves it.
- Two operands of the same family must have provably equal origin tags. Otherwise reject the arithmetic at compile time. Separate families remain incompatible. To choose one origin explicitly, extract the other operand's payload with `base`. Applying `base` to both operands yields an ordinary integer calculation.
- A chain of arithmetic operators keeps its origin until the next destination or observation. Crossing an endpoint in an intermediate result alone does not change the tag.

```text
let pet: Pet = Egg(0);
let next: Pet = pet + 1000;    // Phoenix(999)
print(typeof(next));           // Phoenix
print(typeof(pet));            // Egg

let a: Pet = Egg(5);
let b: Pet = Chicken(30);
let bad: Pet = a + b;               // error, different origins
let chosen: Pet = a + base(b);      // starts at Egg, stores Chicken(35)
let raw: int = base(a) + base(b);   // unnamed integer, 35
```

These examples use the family declared above. The following precedence determines how to obtain the starting tag.

1. A complete member or family value carries its own validated tag. Copy or move that tag together with the payload, subject to lifetime rules. Apply [family lifetime limits](#family-lifetime-limits) to completed values as well as to numeric updates.
2. A pending family result uses its origin for both new and existing typed destinations, including bindings, function returns and direct observation. The previous tag of a destination cannot override an expression's origin.
3. If an explicit family destination receives a pending expression carrying one of its member identities, inject the pending result into that family **before** finalizing it. Its member identity supplies the origin. This includes an annotated binding, assignment to an existing family binding, a typed parameter, a return, a typed aggregate component and a family constructor. No surrounding family is inferred merely because a member occurs in a family declaration. A nested explicit constructor still completes first.
4. An untagged integer assigned to a live family binding uses that binding's active tag. An untagged integer entering a fresh destination, including a moved binding, parameter, return, component or constructor, must match exactly one member without a boundary action. Otherwise require an explicit member constructor.

```text
let p: Pet = Egg(9) + 1;     // inject pending Egg, store Chicken(10)
let q: Pet = Pet(Egg(9) + 1);  // same result
let r: Egg = Egg(9) + 1;       // error, Egg cannot transition
let s: Pet = Egg(10);        // error, inner Egg constructor must finish first
```

These cases use the `Pet` declaration above. A member operand is never promoted just to make an otherwise invalid mixed-name arithmetic operation type-check.

#### Update order

Use these steps whenever a pending result or numerical update has a starting tag. They replace the ordinary destination check. Check the full union only at final validation, before commit. For a direct refinement such as `Pet[0..9]`, require the candidate to fit the starting variant and the refinement without a boundary action. An explicit inner constructor may already have completed a transition.

1. Evaluate the candidate once and choose the starting tag as specified in [family arithmetic](#family-arithmetic). After any permitted member injection, a numeric update must be untagged or carry the same family identity.
2. Test the candidate against the current variant. If it fits, select that variant and proceed to step 4. Otherwise consult that variant's boundary action, even if the candidate already fits another member.
3. For `evolve(T)`, switch the pending variant to `T` and repeat step 2 with the original candidate. Stop on a repeated visit to the same variant. For `die`, follow [invalidation](#invalidation-by-die) on the existing destination and stop before step 4. For any other action, apply the ordinary rule once within the current variant. An omitted action is strict. Prove safety for every reachable strict side using the active variants and candidate values possible at this point. If proof fails, require an explicit guard.
   A repeated visit is a failure of this update, not a declaration error for a reverse edge. Diagnose a known failing route at compile time. A runtime revisit fails before commit. Outside a family destination, a triggered `evolve` fails under the same timing rule.
4. Require the payload to pass the chosen member's check and the ordinary union and family checks. The tag must agree with the unique accepting member. Apply [family lifetime limits](#family-lifetime-limits) and commit the tag, payload and limits together in one write, or supply the completed value directly for observation. A failure preserves the original tag and payload and installs no new limits.

A family predicate, inherited family constraint or direct refinement is strict. The checker must establish it for every possible final payload before accepting the write. A family membership guard alone does not prove the starting tag or authorize a transition. For example, when a numeric assignment to a live family starts at a variant with a strict upper side, membership in a different variant cannot bypass that strict side.

In the example, subtracting 110 takes 115 to 5. The route goes through `Chicken` before reaching `Egg`. As a separate case, starting at `Egg(0)` and adding 1000 takes the candidate through `Chicken` to `Phoenix`, whose clamp stores `Phoenix(999)`. Rejecting 1000 against the union first would incorrectly skip that action.

#### Family lifetime limits

Apply these rules to the first construction of a family value, a completed member entering a family, a draw, a reassignment and the final result of a transition. The same rules govern an immediate observation of a pending result.

1. Keep all applicable limits from the inputs and any live destination. Treat reinitialization after a move as fresh construction. For a live destination, perform exactly one [atomic replacement](#atomic-replacement), even if the tag changes.
2. Only the final selected member and the family supply new restrictions. Merely visiting a variant during `evolve` does not activate its limits. A member constructor that has already completed has already activated its own restrictions.
3. At successful commit, activate any previously absent restrictions of those declarations. For direct observation, use the instant the result becomes final, before observing it. Start a new `@expires(d)` deadline at that instant plus `d` and retain the earliest applicable deadline. A new `@uses(n)` or `@writes(n)` counter starts with `n` remaining operations. The write that first installs a counter is its initialization. An immediate observation must satisfy the newly active read limits.
4. Keep each activated restriction when leaving its member. Re-entry never restores a counter or restarts a timer. If independently acquired limits from the same declaration meet, preserve all of them. Count a shared read counter once per operand occurrence and a shared write counter once per successful reassignment. Every applicable limit must permit the operation. Whenever a restriction propagates through a move, return or computation, its activation history travels with it.

A failed update installs no restrictions and consumes no write. Reads and draws already performed remain spent. A successful `die` charges one write on the existing destination and installs no new member.

```text
type Off is int[0] { overflow => evolve(On); };
type On is int[1] { underflow => evolve(Off); } @uses(1);
family Switch is Off | On;

let mut s: Switch = Off(0);
s += 1;                            // On, one read available at commit
s = 0;                             // Off, the limit remains
s = 1;                             // On again, no reset
print(typeof(s));                  // On, spends the read
print(typeof(s));                  // error, exhausted
```

Here `s = 0;` and `s = 1;` use the current tag to route an untagged candidate. Neither statement reads the old payload. A compound update such as `s -= 1` would read it before writing.

## Diagnostics and test cases

English is the default diagnostic language. The [v0.1.0 compiler](compiler.md#explain-a-code-or-check-in-japanese) also provides Japanese text diagnostics for `kakoi check`. The primary diagnostic of a rejected check has a stable code, a source location and a reason. Identify the relevant name, expected type or constraint when available. Include the actual value, inferred range or violating subset when available and safe to disclose. Wording, display columns, explanatory notes and suggested repairs may vary.

### Primary diagnostic

Determine the primary diagnostic from the following order. The phase belongs to the failed obligation, independently of when the implementation discovers it. Compare phase number first, then the starting byte of the primary source span, then the ending byte. Break remaining ties by loop rank and then by code order within the phase. Spans are half-open offsets from byte zero of the original UTF-8 input. This rule is independent of the order in which passes, threads or a solver discover errors. At the same source occurrence in a loop use its first failing rank before breaking a code tie. In nested loops compare rank tuples from outermost to innermost. Within an `odds` calculation use the prescribed path order below. Additional diagnostics cannot replace the primary one.

| Phase, in order | Codes, in tie order | Application |
| --- | --- | --- |
| 1. Input | `InvalidEncoding`, `InvalidToken` | Malformed UTF-8, illegal token, escape, literal, pattern or unterminated comment |
| 2. Grammar | `SyntaxError` | No complete parse under the lexical and contextual grammar |
| 3. Configuration | `UnsupportedExtension` | A construct requires a disabled extension |
| 4. Declarations | `DuplicateBinding`, `InvalidEntry`, `UnknownType`, `UnknownName`, `DependencyCycle`, `InvalidDeclaration` | Registration, scope, entry point, resolution, dependency cycles and malformed declarations |
| 5. Structural typing | `WrongArity`, `NotMutable`, `WrongType`, `InvalidOperation`, `InvalidPolicy`, `InvalidEffect` | Signatures, names and component compatibility, result forms, capabilities, actions, purity and forbidden effects |
| 6. Required constants and domains | `ZeroDivisor`, `InvalidIndex`, `PredicateError`, `InvalidCorrection`, `InvalidDomain`, `InvalidOdds`, `ConstraintViolation`, `MissingEvidence` | Closed errors, domain and metadata requirements, reset constants, exact probability and other mandatory constant checks |
| 7. Reachable flow | `InvalidState`, `OwnershipConflict`, `DeniedAccess`, `ZeroDivisor`, `InvalidIndex`, `PredicateError`, `InvalidCorrection`, `InvalidOrigin`, `ConstraintViolation`, `MissingEvidence`, `MissingReturn` | Binding state, moves, permissions, known operation failures, family origins, writes and fallthrough |

Decode the entire file before tokenization. For bad encoding, identify the first invalid sequence. For a malformed token use the offending token from its opening byte. For a parse failure use the first token that cannot extend any viable prefix, or the empty span at end of file for premature end. For a missing entry point use end of file. An invalid entry signature points to its declaration name. If a declaration named `main` exists but has the wrong kind, point to its name as well. A duplicate points to the later name. A dependency cycle points to its earliest declaration and identifies all members of the cyclic strongly connected component.

For an operation use the operator token, opening index bracket or callee name. For a binding or assignment obligation use the destination identifier. For an argument, return, component or explicit constructor input use the full candidate expression. For a failed permission or state check use the occurrence requiring that operation. For a declaration requirement use the offending clause, or the declaration name if no clause exists. Missing return points to the closing brace. Other failures use the smallest enclosing construct requiring that check. A disabled feature points to its introducing keyword, action or attribute marker. A failure of a required predicate or correction belongs to its application site, with the failing body location as a related span. A separate closed error in the body is checked independently.

Assign a failure to exactly one phase. After the structural checks, a closed constant error belongs to phase 6 even in a function body. A payload or permission check that needs a parameter, a mutable flow fact, an actual allowance or a loop rank belongs to phase 7. The exact execution of a closed probability model belongs to phase 6, including modeled local limits. A declaration's type dependency cycle belongs to phase 4. A prohibited effect or unproved termination in a validation helper belongs to phase 5, unless a dependency cycle already prevents the check. A required proof of domain eligibility belongs to phase 6. Use `WrongType` for incompatible nominal or component types and `InvalidOperation` for a missing operator capability. Use `InvalidDeclaration` for other declaration defects and `InvalidOperation` for other structural expression or statement defects. A required origin that is absent or unproved is `InvalidOrigin`. Check this flow obligation in phase 7. A fresh untagged initialization uses its own membership rule. A strict payload mismatch remains a constraint check. A `where` clause with an invalid result type is a structural error even if no candidate reaches it.

For state and permission failures use `InvalidState` for access to a moved, dead or known expired binding, `OwnershipConflict` for an illegal transfer or borrow of a live value, and `DeniedAccess` for an exhausted required counter. A moved mutable binding still permits plain reinitialization. Suppress the payload consequences of any failed access. If failures have identical primary code and span, emit that one primary diagnostic and place distinct details in related notes.

Rank only failures whose prerequisites succeeded. Suppress consequences of an unresolved name, ill-typed operand or failed evaluation. Check independent siblings, declarations and closed subexpressions even when another fails. For example, a zero divisor inside a write prevents a candidate from reaching that write. There is no additional destination violation for that candidate.

A predicate returning false participates in membership classification. A failure while evaluating that predicate is `PredicateError`. A failed correction or repeated routing visit is `InvalidCorrection`. Use `InvalidOdds` at the `odds` keyword for an otherwise well-typed model with a failing positive-probability execution. Independent structural or closed errors in the block keep their own codes. Traverse modeled draws depth first in expression order, with alternatives in enumeration order. Report the first failing path and its underlying cause.

Diagnostics must never perform additional user-visible reads. Test state, ownership and permission before using the protected operand for flow evaluation. A denied observation cannot supply a constant, select a different error or reveal a value through an inferred range, location or related note. Report the public expected type and the failed check.

For a transfer requiring no read, retain the type and restrictions. If the binding has no remaining read, use only public declared domain facts for payload-dependent static decisions, even through `base`. If the remaining count is unknown, discharge the required runtime check before any observation. Do not expose a possibly unreadable initializer in a diagnostic. Apply the same restriction to protected components. The transfer itself does not grant a read or erase the limits.

Runtime failures follow execution order, including expiry precedence and atomic checks, independently of this static ranking.

### Diagnostic example

```text
fn display(x: int[1..100]) {
    let small: int[0..50] = x;
}
```

Check this example as a declaration fragment. The code and primary span are required. This rendering uses one-based lines and columns.

```text
example.koi:2:9  [MissingEvidence] Cannot prove that x satisfies int[0..50].
    let small: int[0..50] = x;
        ^^^^^
    Inferred range      int[1..100]
    Possible violations 51..100
    Check x <= 50 before assigning it to small.
```

The cases below illustrate the required results for this edition. Inline expressions, headers and assignment fragments may omit their enclosing statement. Complete statements and declarations follow the [terminator rules](#terminators-and-blocks). Type names refer to the declarations in the corresponding sections. Each row starts with fresh bindings.

| Rule | Input | Expected result |
| --- | --- | --- |
| Membership | `24 in Hour` | `false`, with no wrapping |
| Constructor | `Hour(-1)` | 23 |
| Multiple wraps | `Hour(49)` | 1 |
| Reflection | 23 with `=> bounce` on `[0..10]` | 3 |
| Singleton | −8 with `=> bounce` on `[7..7]` | 7 |
| Open endpoint | `10 in Index` | `false` |
| Noncontiguous range | `150 in ValidID` | `false` |
| Nominal identity | Assign a `Battery` variable directly to `HP` | Compile-time error even if both ranges match |
| Narrowing | Assign `x: int[1..100]` to `int[0..50]` inside `if (x <= 50)` | Accepted |
| Strict write | Assign `70000` to `Port` | Compile-time error |
| One write | Starting at 90 with `=> clamp` on `[0..100]`, assign `90 + 20 - 20` | 90 |
| Two writes | Starting at 90 with `=> clamp` on `[0..100]`, apply `+= 20` then `-= 20` | 80 |
| Reset | `PlayerHP(0)` | 100 |
| Custom action | `Money(30000)` | Rejected after one action |
| Unicode lengths | `"ハ" in string[len: 1, bytes: 3]` | `true` |
| Record invariant | `{ start: 5, end: 4 } in Period` | `false` |
| Array uniqueness | `[1, 5, 5, 18, 30, 42] in Lottery` | `false` |
| Set cardinality | `Either::size` | 15 |
| Set difference | `OnlyA::max` | 4 |
| Stepped range | `Odd::size` | 50 |
| String cardinality | `HamWord::size` | 28 |
| Weighted draw | Probability of `Rarity.Legendary` | 1/20 |
| Unsupported sampling | `?int` | Diagnostic |
| Exact probability extension | Draw two dice independently and sum to 7 | 1/6 |
| Lifetime extension | Read `HeartRate` exactly 3 seconds after construction | Expired |
| Transition extension | Start at `Phoenix(115)` in `Pet` and subtract 110 | `Egg(5)` |
| Nominal arithmetic | Assign `b + 0` with `b: Battery` to `HP` | Compile-time error |
| Explicit conversion | `HP(base(b + 0))` with `b: Battery` equal to 80 | `HP(80)` |
| Broad declared mutable type | In `change`, assign 100 to `x` | Accepted, declared `int` and flow `int[100]` |
| Annotated mutable type | In `change`, assign 100 to `y` | Compile-time error |
| Family update | Start at `Egg(0)` in `Pet` and add 1000 | `Phoenix(999)`, one write |
| Deadline propagation | Average two live readings expiring at 3s and 4s, then read at 3s | Expired |
| Step overflow | `OddScore(100)` | 1 |
| Step gap | `OddScore(98)` | Compile-time error |
| Name resolution | `box.value`, `Status.size`, `Status::size` in the collision example | 10, the enum variant, 3 |
| Infinite enumeration | `for (x in int[1..]) { print(x); }` | Compile-time error |
| Explicit membership | Check membership of a fresh one-use `Ticket`, then print it | Compile-time error, second read |
| Internal validation | Initialize a fresh one-use `Ticket` and print it once | Accepted |
| Field read | Print `record.item` from a fresh one-use record | One read of the record |
| By-value call | Move a one-use value to a parameter, then read the original | Compile-time error |
| Repeated reads | Add a one-use integer to itself | Rejected, two reads required |
| Draw grammar | `3?Dice` and `(?Dice)` | Three draws in an array and one scalar draw, respectively |
| Reserved identifier | `let type: int = 1;` | Syntax error |
| Contextual identifier | `let clamp: int = 1;` | Accepted |

### Decision cases

Each row is independent. Use executable mode with a valid entry point and the required extensions unless stated otherwise. An expected code denotes the primary diagnostic. The first four rows use strict destinations.

| Rule | Input | Expected decision |
| --- | --- | --- |
| Inclusion | Store `?int[0..9]` in `int[0..9]` | Accept |
| Disjointness | Store `?int[10..11]` in `int[0..9]` | Reject with `ConstraintViolation` |
| Partial overlap | Store `?int[0..10]` in `int[0..9]` | Reject with `MissingEvidence` |
| Opaque condition | Store an unrestricted `int` parameter directly in `Even` | Reject with `MissingEvidence` |
| Same operand | Bind `let z: int[0..0] = x - x;` for parameter `x: int[0..9]` | Reject with `MissingEvidence` even with algebraic optimization |
| Constant operands | Use the same write after `let x: int = 3;` instead of a parameter | Accept |
| Verified value | Check the guarded `cancel` example | Accept |
| Changed value | Inside the true arm of `if (x in Port)` for a mutable `int` initialized to 80, write zero to `x` and then store it in `Port` | Reject with `ConstraintViolation` |
| Join | Assign either 0 or 10 to a mutable `int` on two reachable arms and then store it in `int[0..9]` | Reject with `MissingEvidence` |
| Skipped constant | Evaluate `false && (1 / 0 == 0)` | Reject with `ZeroDivisor` |
| Skipped use | Evaluate `false && (x in int)` for a live integer with zero reads | Accept without charging the read |
| Protected operand | For `type T is int @uses(0);`, initialize `x: T` with 1728 or 1729 and evaluate `print(1 / (x - 1729));` | Reject both with `DeniedAccess` at the read of `x` |
| Unknown divisor | Print `1 / d` for an unrestricted `int` parameter | Accept with a runtime zero check |
| Unknown strict write | Store that quotient in `int[1]` without a guard | Reject with `MissingEvidence` |
| First iteration only | Bind a restricted value before a loop over `int[1]` and move that same outer binding once per rank with no later use | Accept |
| Second iteration | Repeat the preceding example over `int[1..2]` | Reject with `InvalidState` at the second move |
| Phase precedence | One function contains `print(1 / 0);` followed by `print(unknown);` with no such binding | Reject with `UnknownName` |
| Independent errors | Use `print(first, second);` where both names are unbound | Reject with `UnknownName` at `first` |
| Failed prerequisite | Use `let x: int[1] = 1 / 0;` | Reject with `ZeroDivisor` only for this expression |
| Disabled extension | Use `odds` in a skipped branch with exact probability disabled | Reject with `UnsupportedExtension` |
| Ineligible set | Draw `?int` | Reject with `InvalidDomain` |
| Missing finite cover | Request `OnlyZero::size` for `type OnlyZero is int where value == 0;` | Reject with `MissingEvidence`. The predicate supplies no finite cover |
| Explicit cover | Request `OnlyZero::size` for `type OnlyZero is int[-1..1] where value == 0;` | Accept with result 1 |
| Failed predicate | For `type Inv is int where 1 / value > 0;`, bind `let n: Inv = 0;` | Reject with `PredicateError` |
| Correction failure | Apply `Money(30000)` from the custom action example | Reject with `InvalidCorrection` |
| Forbidden transfer | Execute `x = x;` on a live restricted mutable binding | Reject with `OwnershipConflict` |
| Model failure | Evaluate `odds { 1 / ?int[0..1] == 1 }` | Reject with `InvalidOdds` and identify the zero outcome |
| Return coverage | Check `fn f(b: bool) -> int { if (b) { return 1; } }` | Reject with `MissingReturn` at the closing brace |
| Interrupted computation | Exhaust a documented rank budget before completing a required finite loop check | Incomplete with `ResourceLimit` |
| Observable optimization | Print `x - x` for a stored integer with one remaining read | Reject with `DeniedAccess` at the second read |

### Syntax conformance cases

Check each fragment independently in the indicated context. Use the [`Pet` declarations](#type-transitions) for the family examples. A syntax rejection occurs before type checking. Each example with a declaration uses a fresh module fragment. Assume the relevant extensions are enabled unless a case explicitly tests core-only behavior.

| Rule | Input | Expected result |
| --- | --- | --- |
| Policy and attribute | `type Clock is int[0..23] => wrap @writes(3);` | Wrap out-of-range writes. Initialization leaves three replacements available. |
| Policy position | `type T is int[0..9] @wrap;` or `type T is int[0..9] @uses(1) => wrap;` | Reject both syntactically. |
| Arrow in a value | `let f: int = x => x;` | Syntax error. |
| Direction | `type T is int[0..9] { overflow => clamp; };` | Strict below zero and clamped above nine. |
| Direction spelling | `type T is int[0..9] { > => clamp; };` | Syntax error. |
| Duplicate direction | `type T is int[0..9] { underflow => clamp; underflow => wrap; };` | Reject the repeated direction during declaration checking. |
| Ineligible action | `type Angle is float[0.0..360.0) => wrap;` | Parses, then fails the integer interval requirement. |
| Named union | `type Plain is Egg \| Chicken \| Phoenix;` | A value of `Plain` has no tag. Reject `typeof(Plain(5))`. |
| Tagged family | `let p: Pet = Egg(9) + 1;` | The tag becomes `Chicken`. |
| Family composition | `family F is Egg \| Chicken[10..20];` or `family F is Egg \| Chicken => wrap;` | Syntax error in both declarations. |
| Family name | `let family: int = 1;` | Syntax error even in a core-only implementation. |
| Draw refinement | `?int[7]` and `(3?int[7])[1]` | Both yield 7. The second expression indexes a completed array. |
| Draw selection | `?int[7][0]` or `?Row[i]` | Syntax error. No fallback from a constraint to an index. |
| Control flow | `if (true) {} else if (false) {} else {}` | Accepted. No semicolon follows any block. |
| Missing parentheses | `if true {}` or `for n in int[1..3] {}` | Syntax error. |
| Block terminator | `fn f() { return }` or `fn f() {};` | Reject the missing statement terminator and the extra function terminator, respectively. |
| Declaration terminator | `type T is struct { n: int; }` | Syntax error even at end of file. |
| Comment boundary | `let n: int = 1 /* carry */ + 2;` | Binds 3. A comment never supplies a terminator. |
| Predicate | `type Even is int where { value % 2 == 0 };` | Accepted. No semicolon inside the predicate. |
| Exact probability | `let p: rational = odds { let n: int[1..2] = ?int[1..2]; n == 1 };` | Exactly `1/2`. |
| Probability terminators | `let p: rational = odds { true; };` or `let p: rational = odds { true }` | Reject the extra inner terminator and the missing outer terminator, respectively. |

### Operator and evaluation cases

Each row is independent. Use the types and bindings in the linked sections. A rejection here is a compile-time error. The examples that demonstrate errors can be checked one statement at a time with the necessary declarations in scope.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Float identity](#scalar-operators) | Assign `t + 0.0` with `t: Temperature` to `Percentage` | Reject the identity change |
| Boolean identity | Assign `!!e` with `e: Enabled` to `Authorized` | Reject the identity change |
| Rational identity | Given `type Price is rational;`, add `rational(1)` to `Price(rational(2))` | `Price` with exact value 3 |
| Mixed arithmetic | `1 + 2.0` | Reject implicit promotion |
| Integer remainder | `-7 % 3` | −1 |
| [Read accounting](#reads-moves-and-writes) | Perform two singleton membership tests on the same one-use integer | Reject the second read |
| Failed membership | Test a one-use integer against a set that excludes it | `false`, zero reads remaining |
| Short circuit | `false && (x in int[1])` for a one-use integer `x` | `false`, one read remaining |
| [Family initialization](#family-arithmetic) | With `pet` at `Egg(0)`, bind `let next: Pet = pet + 1000;` | `next` is `Phoenix(999)` and `pet` remains `Egg(0)` |
| Existing destination | Assign `pet + 1000` from `Egg(0)` to a separate `Pet` binding | Use the expression origin and store `Phoenix(999)` |
| Shared origin | Add two `Pet` values known to be `Egg(5)` and `Egg(6)` | `Chicken(11)` at the binding |
| Different origins | Add `a` at `Egg(5)` and `b` at `Chicken(30)` | Reject ambiguous origin |
| Explicit origin | Bind `a + base(b)` from the preceding case | `Chicken(35)` |
| [Direct recursion](#termination-of-constraint-checks) | Overflow of `Small` calls `Small(value)` | Reject the declaration |
| Indirect recursion | An action on `A` calls a helper that constructs `B` whose action constructs `A` | Reject the dependency cycle |
| [Record equality](#equality-and-ordering) | `array<Person>[unique: true]` | Accepted, all fields have `Eq` |
| Record ordering | `array<Person>[sorted: asc]` | Reject missing `Ord` |
| Partial equality | `array<float>[unique: true]` | Reject possible NaN |
| [Constant capture](#exact-probability) | `let target: int = 1;` followed by `odds { ?Dice == target }` | 1/6 |
| External draw | `let d: Dice = ?Dice;` followed by `odds { d == 1 }` | Reject runtime capture |
| [Lookup](#names-and-scope) | Local `Status = { ok: 7 }` shadows an enum with two variants | `Status.ok` is 7 and `Status::size` is 2 |
| Same scope | Two `let x` declarations in one block | Reject duplicate binding |
| [Observation](#when-a-value-becomes-final) | `h = Hour(23)`, then `print(h + 1)` | 0 |
| Intermediate | `h = Hour(23)`, then `print(base(h + 1))` | 24 |
| Explicit constructor | `print(base(Hour(24)))` | 0 |
| Strict output | `print(Dice(6) + 1)` | Reject out-of-range value |
| [Array delimiters](#lexical-rules) | `let a: array<int>=[1];` | Same declaration as with whitespace around `=` |
| Nested delimiters | `let a: array<array<int>>=[[1]];` | Accepted |
| Ordinary comparison | `2>=1` | `true` |
| Aggregate order | Build `array<Hour>[unique: true]` from `[0, 24]` | Reject duplicate zeros after wrapping 24 |

### Interactions between rules

Each row starts with fresh bindings. Rejection means a compile-time diagnostic.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Boolean observation](#boolean-results-and-boundary-policies) | `false && y` with `y: Yes` in an `if` condition | False, skip the body and do not read `y` |
| Boolean observation | Print `true \|\| n` with `n: No` | True, no read of `n` |
| Logical negation | Print `!y` with `y: Yes` | False, no reset |
| Logical binding | Declare `let result: Yes = false && y;` | Reject storing false as `Yes` |
| Explicit boolean correction | `Yes(false && y)` | `Yes(true)` |
| [Recursive sets](#type-dependencies) | `type X is int[0..1] \ X;` | Reject the direct cycle |
| Indirect cycle | `type A is int[0..1] \ B;` and `type B is A;` | Reject the cycle through `B` |
| Transition edges | `Zero` and `One` refer to each other only through `evolve` | Accepted |
| [Nested membership](#aggregate-literals-in-membership-tests) | `[h + 1] in array<Hour>` for `h = Hour(23)` | False |
| Record membership | `{ hour: h + 1 } in Clock` for `h = Hour(23)` | False |
| Explicit element | `[Hour(24)] in array<Hour>` | True |
| Stored element | Bind `a: array<Hour> = [h + 1]` with `h: Hour = Hour(23)`, then test `a in array<Hour>` | True |
| Mixed array | Use `[Hour(1), 24]` without a contextual element type | Reject incompatible identities |
| Typed array | Assign `[Hour(1), 24]` to `array<Hour>` | Store hours 1 and 0 |
| [Tag observation](#reads-moves-and-writes) | Two `typeof(b)` calls on a one-use `Bit` | Reject the second query |
| Static metadata | Inspect `Bit::size` before the first tag query | Size 2, one read still available |
| Field projection | Bind `t = envelope.ticket` then print `t` | Reject the second read |
| Whole move | Bind `other = envelope` then print `other.ticket` once | Accepted |
| [Pending member](#family-arithmetic) | `let p: Pet = Egg(9) + 1;` | `Chicken(10)` |
| Member destination | `let p: Egg = Egg(9) + 1;` | Reject the standalone transition |
| Completed member | `let p: Pet = Egg(10);` | Reject the inner construction |
| [Float boundary](#classifying-a-failed-check) | `0.0 / 0.0 in Unit` | False |
| NaN correction | `Unit(0.0 / 0.0)` | Reject, no applicable direction |
| Infinite candidate | `Unit(1.0 / 0.0)` | Clamp to 1.0 |
| [Zero draws](#set-operations) | `0?Dice` | Empty array, zero draws |
| Invalid domain | `0?int` or `0?Empty` with `type Empty is int[1..1);` | Reject both |
| [Direct refinement](#additional-constraints-on-a-named-type) | Bind 13 or 25 directly to `Hour[0..11]` | Reject both, no implicit wrap |
| Explicit inner constructor | Bind `Hour(25)` to `Hour[0..11]`, then assign that value to `Hour` | Accept both writes, value 1 |
| New declaration | Construct `Morning(13)`, then assign it directly to `Hour` | Construction yields 1, assignment rejected for distinct names |
| [Array typing](#array-literal-typing) | Initialize `let mut xs: array<int> = [1, 2];` and assign `[3, 4]` | Accepted, declared type remains `array<int>` |
| Empty literal | Check `let a = [];` and `let b: array<int> = [];` | Reject the first for its missing binding type, accept the second |
| Named array elements | Store `[Hour(23), Hour(23) + 1]` in `array<Hour>` | `array<Hour>` containing 23 and 0 |
| [Boolean writes](#boolean-results-and-boundary-policies) | Store `false`, `!true`, `1 == 2` or `2 in int[0..1]` directly in `Yes` | Reject all four |
| Boolean result | Return `x > 0` or `!(x <= 0)` from a function taking `x: int` and returning `Yes` | Reject both without proof |
| Explicit correction | Store `Yes(1 == 2)` in `Yes` | Accepted, true |
| [Signed zero](#equality-and-ordering) | For `type FloatZero is float[-0.0..0.0];`, inspect size, extrema and enumeration | Size 1, both extrema and the sole enumerated value are positive zero |
| Zero draw | Evaluate `odds { 1.0 / base(?FloatZero) > 0.0 }` | 1 |
| Ordinary division | `1.0 / -0.0 < 0.0` | True |
| [Aggregate move](#ownership-and-observation-of-aggregates) | Store a fresh `Ticket` binding in an array or record, then read the component once | Accepted, original binding unavailable |
| Whole observation | Print a fresh `Pair`, then print its left ticket | Reject the second output |
| Separate paths | Print the left ticket of a fresh `Pair`, then the right | Both succeed |
| Shared counter | With `type N is int @uses(2);`, bind `x: N = 1`, then `y = x + 0`, then `a = [x, y]` | One whole `print(a)` succeeds and exhausts the shared counter |
| [Timed local](#exact-probability) | Draw `?Timed` locally in `odds`, directly or as a field of a drawn record | Reject both |
| Independent paths | Bind `x = ?Once` inside `odds` and test `?bool && x == 1` | 1/4 |
| Failing path | Bind `x = ?Once` inside `odds` and test `x == 0 \|\| x == 1` | Reject the block because the path with 1 reads twice |

### Inference, sets and ownership cases

Check each row independently. Use fresh values and the declarations in the linked sections. A known violation requires a compile-time diagnostic. The timed cases state when the runtime checks take place.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Common width](#array-literal-typing) | Store `[low, high]` from `u8[0..3]` and `u8[4..7]` in `array<u8>`, then assign `[256]` | Reject reassignment |
| Mixed integers | Store mixtures of `u8` with `u16`, `i8` or the literal 5 in `array<int>` | Each is checked as `array<int>` |
| [Independent constraints](#types-and-constraints) | Declare `Matrix` and check `[[1,2],[3,4],[5,6]] in Matrix` | Accept the declaration, true |
| Field constraints | Declare `struct` fields `a: string[len: 1]` and `b: string[len: 2]` | Accept both lists |
| Duplicate constraint | Declare `BadRow` with two `len` conditions in one list | Reject the declaration |
| [Sign-sensitive sets](#signed-zero-in-set-expressions) | Form `Neg & Pos`, `Z \ Neg` or `Neg \| Pos` | Reject all three expressions |
| Sign-sensitive helper | A predicate tests a zero component's sign through a helper and the type is an operand of intersection | Reject the intersection |
| Stable operands | Inspect `Same::size` and `Same::min` | 1 and positive zero |
| Standalone predicate | Test negative zero and positive zero separately against `Neg` | True and false, respectively |
| [Return transfer](#returning-values) | Bind the result of `identity(Pass(7))`, then print it | One successful read |
| Computed return | Bind the result of `derive(Pass(8))` to a declared `Pass`, then print it | Reject the read; the addition spent the inherited allowance |
| Selected return | Bind the result of `select({ item: 9 })` to a declared `Pass`, then print it | Reject the read; selection spent the inherited allowance |
| Indexed return | Return `xs[0]` from a parameter of type `array<Pass>[len: 1]` | The selection consumes a fresh element's only read |
| [Moved component](#ownership-and-observation-of-aggregates) | After initializing `x` and `y` in the temporary example, print `[x]` or bind `a = [x]` and print `a` | Either consumes the last shared read, a subsequent read of `y` fails |
| Temporary computation | With the same setup, print `[x + 0]` directly | Succeeds with one remaining read, leaves zero |
| Independent paths in a temporary | With the same setup, print `[y + 0, x]` | Reject the observation of the moved component after the addition spends the last read |
| No allowance | Print a freshly constructed array containing an element with `@uses(0)` | Reject the observation |
| Immediate return | Evaluate `print(derive(Pass(8)))` | Prints 8, the addition already read the operand |
| Temporary tag | Change the restriction on `On` to `@uses(0)`, start with `s` at `Off(0)` and evaluate `typeof(s + 1)` | Reject the observation of the new tag |
| Multiple operands | Compare a stored array with itself when its sole element has one use remaining | Reject the second operand |
| [First activation](#family-lifetime-limits) | Update `Off(0)` to `On` in a `Switch` and query the tag twice | Only the first query succeeds |
| Re-entry | Give `On` two uses, spend one, assign 0 then 1, and query the tag | One read on re-entry, zero after the query |
| Intermediate variant | Route a single update through a member with `@uses(1)` to an unrestricted final member from an unrestricted source | No counter installed by the intermediate visit |
| Deadline | Enter a member with `@expires(3s)` at 2s, leave at 3s and re-enter at 4s with no earlier deadline | Expired at 5s |
| Write allowance | Enter a member with `@writes(1)` from an unrestricted member, then reassign twice | Entry installs the counter, only one further write succeeds |
| Failed update | Reach a prospective member with new restrictions but fail final validation | No new limits or write charge, completed reads remain spent |

### Aggregate writes, ordinary sets and invalidation

Each row starts with fresh bindings. A known violation requires a compile-time diagnostic.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Contextual literal](#writes-of-completed-aggregates) | Initialize `array<Hour>` from `([24])` | One element, `Hour(0)` |
| Stored array | Bind `raw = [24]`, then initialize `array<Hour>` from `raw` | Reject the element type mismatch |
| Guarded array | With `xs = [1]`, test `xs in array<Hour>` and write `xs` to `array<Hour>` on success | Test true, reject the write |
| Empty array | Pass an existing empty `array<int>` to an `array<Hour>` parameter | Reject, even with zero elements |
| Inner refinements | Return a stored `array<int[0..3]>` as `array<int>` or the reverse | Reject both directions |
| Outer refinement | Write `raw = [24]` to `array<int>[len: 1]` | Accept the proven length |
| Record | Call `Clock(record)` and `Clock({ hour: record.hour })` with `record = { hour: 24 }` | Reject the first, store `Hour(0)` in the second |
| Nested component | Use a completed `array<int>` as a field declared `array<Hour>` in a new record literal | Reject the field write |
| [Ordinary sets](#lifetimes-of-set-results) | With the one-use `A` and two-use `B`, construct fresh 1 in `A \| B` and `A & B`, and fresh 0 in `A \ B` | Each permits three successive reads |
| Own restriction | Read a fresh `Limited` twice | Reject the second read |
| Single source | Read a fresh value of `type Copy is A;` twice and independently do the same for `type Union is A \| A;` | Only the second read of `Copy` fails |
| Converted source | After one read of `source: B`, bind `U(base(source))` and read the result twice | Reject the second read |
| Earlier deadline | Convert a value expiring at 3s into an unrestricted union at 2s | A read at 3s fails |
| Nested restriction | Construct a fresh `array<A \| B>` and a fresh `array<A>` from `[1]` | Only the latter element has the one-use limit |
| Aggregate sets | Combine `array<A>[len: 1]` and `array<A>[len: 2]` by union | Retain element type `A` and its one-use limit |
| Incompatible aggregate sets | Combine `array<A>` and `array<B>` by union | Reject the distinct element types |
| [Write permission](#invalidation-by-die) | Apply `-= 1` to `locked` and `f` separately, both at 0 | Reject `locked`, invalidate `f` with one write |
| Exhausted budget | Initialize `f: Fuse` at 1, assign 0, then assign -1 | Reject invalidation after the only write |
| Shared budget | Initialize `let mut f: Fuse = 0;`, bind `let mut g: Fuse = f + 0;`, invalidate `f`, then assign 1 to `g` | Reject the last assignment, shared write spent |
| No destination | Initialize a `Fuse` with -1, evaluate `Fuse(-1)` inside an assignment, or print `Fuse(0) - 1` | Reject all three |
| Family invalidation | With one family write remaining, reach `die` after `evolve` | Consume one destination write, invalidate the binding and activate no new member |

### State, permission and comparison cases

Each row is independent. The lifetime examples assume no unmentioned restrictions. A known violation requires a compile-time diagnostic.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Reinitialization](#binding-states) | Move `t: Ticket` out of a `let mut` binding, assign a fresh ticket to `t`, then print both | Each ticket permits one read |
| Immutable source | Move a `let` binding, then assign to it | Reject the assignment |
| No old value | After moving a restricted integer out of a `let mut` binding, try `+= 1` | Reject the implicit read |
| Fresh destination | Move a `let mut` binding with zero writes left into another binding, then initialize the vacated variable from a fresh literal | Initialization costs no write and the transferred value still has zero writes |
| Returning the old value | Move an exhausted one-use value out of a `let mut` binding, then move it back with plain `=` | Live, still zero reads |
| Failed initialization | A runtime boundary action fails while initializing a moved `let mut` binding | Destination remains moved |
| Conditional move | Move a `Ticket` in only one branch, then print the original after the join | Reject the possible use after move |
| Conditional restore | After the same branch, assign a fresh literal to the original `let mut` binding on both paths before reading | Check replacement on the live path and initialization on the moved path |
| Terminal states | Assign a fresh value after expiry or successful `die` | Reject both operations when known, otherwise fail at runtime |
| Family reinitialization | Move a restricted family value out, then assign an untagged integer matching no member to the moved `let mut` binding | Reject, no previous tag can provide a correction |
| [Copy](#value-ownership) | Bind `y = x` for an unrestricted integer and print both | Both bindings remain live |
| Restricted component | Transfer a record whose only restriction is on a nested field | Entire source moved, nested restriction retained |
| Target reservation | For a restricted mutable `x`, evaluate `x = x;` | Reject the move out of the target |
| [Read exhaustion](#operation-permissions) | Consume the last read of a value, then move it | Move succeeds, reading the receiver fails |
| Write exhaustion | Print a live readable value with zero writes, then try to replace it | Read succeeds, replacement fails |
| Independent budgets | Replace an integer with zero reads and one write using a literal | Write succeeds, zero reads and zero writes remain |
| [Nested field](#atomic-replacement) | Replace a `Box` whose `item` has zero writes | Reject the entire write |
| Removed element | Replace a nonempty `array<Frozen>` with `[]` | Reject, removed elements count |
| New element | Replace an empty unrestricted `array<Frozen>` with `[1]` | Accept, the new element has zero writes |
| Persistent index | Replace `[1]` with `[2, 3]` using `array<Slot>`, then with `[4, 5]` | Reject the second write, index 1 keeps its allowance |
| Shared write | With `type N is int @writes(2);`, bind `x: N = 1`, `y: N = x + 0`, then `let mut a: array<N> = [x, y];` and replace `a` once | One write remains on the shared counter |
| Atomic failure | One nested counter has 1 write left and another has 0 at runtime | Fail without charging either or replacing any payload |
| Restricted input | Pass a restricted integer through `base` to a plain `int` parameter, transfer that parameter into a local and read the parameter again | Reject the read, the parameter was moved |
| Single iteration | Move a ticket once in a loop over `int[1]` and never use the source again | Accepted, no second iteration |
| Failed transfer | A constructor takes ownership of a restricted source and fails its runtime check before storing the result | Source remains moved, no destination write |
| [Nested names](#comparison-compatibility) | Compare `left` and `right` from the comparison example for equality | Reject the HP and Battery mismatch inside the field |
| Empty operands | Compare empty arrays of `HP` and `Battery` | Reject before inspecting lengths |
| Same name | Compare `lows < highs` from the comparison example | True, different refinements of HP |
| Mixed widths | Compare equal singleton arrays of unnamed `u8` and `i16` values | Equal |
| Partial comparison | Compare two `array<float>` values whose elements may be NaN | Reject, scalar partial comparison does not lift to arrays |
| Ordered records | Order arrays of records whose fields are all integers | Reject, records lack ordering |

### Index and rational constraint cases

Each row is independent. Use the declarations in the linked sections. A statically known violation requires a compile-time diagnostic. Times are measured from construction unless otherwise specified.

| Rule | Input | Expected result |
| --- | --- | --- |
| [Index read](#index-permissions) | Use `base(i)` for a fresh `Blocked` in `[0, 1][base(i)]` or `"AB"[base(i)]` | Reject both, zero index reads available |
| One use | For `type OneIndex is int[0..1] @uses(1);` and `i = OneIndex(1)`, print `"Aハ"[base(i)]` | Print ハ, one index read and no second charge |
| Computed position | With the same setup, print `"Aハ"[base(i + 0)]` | Print ハ, the addition already read the index source |
| Shared allowance | Evaluate `xs[base(k)]` in the `Shared` example | Index and selected path consume the two remaining reads |
| Shared exhaustion | Change `Shared` to two uses in that example | Construction spends one, the index spends one, reject the path read |
| Separate occurrences | Use the same unnamed one-use index twice in `grid[i][i]` | Reject the second index read |
| Index-only counter | Bind a result from an unrestricted array using a one-use position and read the result twice | Both reads succeed, the index was observed once |
| Failed bounds | With a runtime one-use position outside a nonempty array, evaluate the selection | Fail after consuming the index read, no path charge |
| Short circuit | Evaluate `false && ([0, 1][base(i)] == 1)` with a fresh one-use `i` | False, no move or read of `i` |
| [Chained indexing](#index-evaluation) | Resolve `rows[i][j]` with an invalid runtime first position | Stop before evaluating `j` |
| Unicode | Index `"Aハ"` at 1 and at 2 separately | Select ハ at 1, reject 2 |
| Deadline | Bind `picked` as in the `TimedIndex` example and read it at 1s | Expired |
| Earliest deadline | The receiver expires at 5s and the two indices expire at 2s and 4s, all selected before 2s | The selected result expires at 2s |
| [Integer bounds](#rational-constraints) | Check `rational(0)` and `rational(1)` against `rational[0..1]` | Both true |
| Exact endpoints | Test `rational(1) / rational(3)` against `rational[1/3..2/3]` and `rational(1/3..2/3]` | True then false |
| Named refinement | Test `rational(1) / rational(2)` against `Half` | True, inclusive endpoint |
| Normalization | Count `rational[-1/2 \| -2/4 \| 0 \| -0/7 \| 1/2 \| 2/4]` through a named type | Size 3 |
| Structural equality | Assign a stored `array<rational[0..1/2]>` to `array<rational[0/3..2/4]>` | Accepted, decoded bounds agree |
| Invalid denominator | Declare `rational[1/0..2]` or `rational[3..1/0]` | Reject both at compile time |
| Invalid syntax | Declare `rational[1/-2]` or `rational[1/2/3]` | Syntax error |
| Wrong context | Declare `int[1/2..1]`, `float[1/2]`, `rational[0.5]` or `rational[0..1 step 1]` | Reject all four |
| Expression division | Evaluate `1/2` and `rational(1) / rational(2)` | Integer 0 and exact rational 1/2 |
| No implicit conversion | Initialize `Chance` directly with `1/2` | Reject the integer result |
| Rational clamp | For `type Cap is rational[0..1/2] => clamp;`, evaluate `Cap(rational(1))` | Exactly 1/2 |
| Draw and index | Given `type Row is array<int[7]>[len: 1];`, evaluate `?rational[1/2]` and `(?Row)[1/2]` | Exact 1/2 and integer 7 respectively |
| Infinite interval | Request size, enumeration or a draw from `rational[0..1]` | Reject all three |
| Finite choices | Evaluate `odds { ?Choices == rational(0) }` | Exactly 1/3 |

### Reset constants and output cases

Each row is independent. Use the declarations in [reset constants](#reset-constants) unless a row supplies its own. Output examples omit the trailing newline.

| Rule | Input | Expected result |
| --- | --- | --- |
| Whole reset | `print(Rate(rational(2)))` | `1/2`, exactly one correction |
| Directional reset | `print(Offset(rational(-2)), Offset(rational(2)))` | `-1/3 0` |
| Integer constant | Declare `type R is rational[0..1] => respawn(1);` and print `R(rational(-1))` | `1` |
| Valid endpoint | `print(Rate(rational(1)))` | `1`, no reset |
| Membership | `rational(2) in Rate` | False, no reset |
| Pending value | With `r = Rate(rational(1))`, print `r + rational(1)` and `base(r + rational(1))` | `1/2 2` in one call |
| Predicate | Declare `type R is rational[0..1] where value != rational(0) => respawn(0);` | Reject the declaration |
| Excluded endpoint | Declare `type R is rational[0..1/2) => respawn(2/4);` | Reject the declaration |
| Zero denominator | Use `=> respawn(1/0)` or `overflow => respawn(0/0);` | Reject at compile time even if no reset is reached |
| Invalid fraction | Use `respawn(1/-2)` or `respawn(1/2/3)` as an entire action | Reject without looking up a function |
| Action resolution | With `fn respawn(i: int) -> rational { return rational(i); }` in scope, compare `overflow => respawn(1/2);` and `overflow => (respawn(1/2));` on separate `rational[0..1]` types | On overflow the built-in supplies `1/2` and the function returns `0` |
| Equivalent zero | Reset with `=> respawn(-0 / 5)` on `rational[0..1]` and print the result of correcting an overflow | `0` |
| Exact digits | `print(rational(9007199254740993) / rational(9007199254740992))` | `9007199254740993/9007199254740992` |
| Wrong base | Use `=> respawn(2/2)` on `int[0..1]` or `=> respawn(0.5)` on `rational[0..1]` | Reject both |
| Integer expression | `Rate(1/2)` | Reject the integer argument, no correction |
| Evaluation failure | `Rate(rational(1) / rational(0))` | Reject division by zero, no correction |
| [Reduced output](#exact-rational-output) | Print ratios 2/4, -2/6, 6/3, 0/7 and 1/(-3) in one call using rational operands | `1/2 -1/3 2 0 -1/3` |
| Exact probability | `print(odds { ?int[1..3] == 1 })` | `1/3` |
| Deterministic correction | `print(odds { Rate(rational(?int[0..2])) == rational(1) / rational(2) })` | `1/3`, only the draw of 2 resets to one half |
| Single read | Given `type OneRatio is rational @uses(1);`, compare `print(x)` and `print(x, x)` in separate programs, each with a fresh `x: OneRatio` equal to one half | The first program prints `1/2`. Reject the second before execution. |
| Argument failure | With a runtime integer `d` equal to zero, evaluate `print(x, rational(1) / rational(d))` for a live, readable rational `x` | No text or newline from this call. The read of `x` stands. |
| Expiry during preparation | The first argument expires at 2s and the last argument finishes at 2s | Fail before emission, no new read or refund |
| [Nested formatting](#output-evaluation) | Print the array and record in the output example | `[1/2, 2/3]` then `{a: 1/2, z: 2/3}` on the next line |

### Cross-chapter conformance cases

Check each example independently with the indicated declarations in scope. Rejections are static unless the example explicitly depends on runtime data or elapsed time. An expected failure stops that execution.

| Rule | Input | Expected result |
| --- | --- | --- |
| Entry point | Check a module containing only `fn f() {}` as an executable | Reject the missing entry point |
| Return form | Check `fn f() { return 1; }` and `fn g() -> int { return; }` separately | Reject both |
| Parameter | Assign to a function parameter or loop variable | Reject each assignment |
| Metadata cycle | Declare `type T is int where value < T::size;` | Reject the dependency cycle |
| Lexical context | Test `"a/b"` against `string[pattern: /a\/b/]` | True, escaped delimiter |
| Pattern rejection | Declare patterns `/[Z-A]/`, `/a{3,2}/` or `/(a)\1/` | Reject all three |
| Whole match | Test `"ABC-1234"` and `"xABC-1234"` against `ProductCode` | True then false |
| Nested typing | Use `[[], [1]]` without context or supply `array<array<int>>` as its destination | Reject the context-free expression, accept the typed write |
| Narrowing width | Declare `type Byte is u8 => wrap;` and bind `b: Byte = Byte(255)` | `base(b + 1)` is `int` 256 and `Byte(b + 1)` stores zero |
| Clipped domain | Inspect the size of `type Tail is u8[250..300];` | 6 |
| Step | Declare `int(0..5 step 2]`, `char['a'..'z' step 2]` or `string[len: -1..4]` | Reject each declaration |
| Skipped error | Evaluate `false && (1 / 0 == 0)` | Reject the constant division by zero |
| Skipped access | Evaluate `false && (x in int)` with a live zero-use integer | False, no read |
| Branch facts | For `x: int`, evaluate `x in Port && Port(x) == x` | Accept the guarded construction on the right |
| Failure order | A runtime index fails while preparing the first argument of a call | Do not evaluate later arguments or enter the callee |
| Float output | Print `-0.0`, `1.0 / 0.0`, `0.0 / 0.0` and `0.1 + 0.2` in one call | `-0.0 Infinity NaN 0.30000000000000004` |
| Empty output | Call `print()` | One LF |
| Float eligibility | Request `float::size` or `?float` | Reject both because NaN is possible |
| Mixed widths | Declare `type Bits is i8 \| u8;` | Underlying `int`, size 384 and extrema −128 and 255 |
| Extrema | Inspect `Coin::min` and iterate over `Coin` separately | Reject the minimum, iterate Heads then Tails |
| Order | Declare `type Words is string["aa" \| "b"];`, iterate over `Words` and inspect `Words::min` | Enumerate `b` then `aa`, minimum `aa` |
| Composite order | Iterate `array<bool>[len: 0..1]` | `[]`, `[false]`, `[true]` |
| Conditional weight | Declare `type Pick is Rarity where value != Rarity.Normal;` and draw `?Pick` | Legendary has probability 1/6 |
| Aggregate weight | Draw `?array<Rarity>[len: 1]` and `1?Rarity` separately | Legendary has probability 1/3 in the first array and 1/20 in the second |
| Exact failure | Evaluate `odds { 1 / ?int[0..1] == 1 }` | Reject the failing path, no renormalization |
| Custom result | Return `false` from a directional correction on an integer | Reject the declaration, incompatible result type |
| Setup time | The first argument expires at 3s and a second argument finishes at 3s | Fail before entering the function, keep earlier effects |
| Effective deadline | A field expires at 3s and its sibling has no limit. Select the sibling at 2s | The selection also expires at 3s |
| Inherited limit | Declare `type Free is Ticket @immortal;` | Reject cancellation of an inherited outer limit |
| Member coverage | Declare a family with a transition target omitted or two members accepting the same integer | Reject both declarations |
| Ordinary union | Use `Egg \| Chicken` inline as an annotation for an untagged 5 | Ordinary union, no tag or transition |
| Family component | Initialize `array<Pet>` with `[Egg(9) + 1]` | One `Chicken(10)` after member injection |
| Fresh tag | Invoke `Pet(1000)` and `Pet(Egg(0) + 1000)` separately | Reject the first, store `Phoenix(999)` in the second |
| Tag query | Apply `typeof` to `Egg(0)` and `Pet(Egg(0))` separately | Reject the standalone member, return `Egg` for the family |
| Routing cycle | A candidate of 1 routes from a singleton 0 to a singleton 2 and back on overflow and underflow | Reject the known repeated visit without committing a write |
| Resource limit | Exact enumeration exceeds a documented implementation budget | Report the limit, never substitute a partial enumeration as the exact result |
| Whole observation | For a fresh `t: Ticket` equal to `"ok"`, test `["wrong", t] in array<string["ok"]>` | False, the second element still consumes its read and `t` stays live |
| Operand failure | Evaluate `[2, 1 / d] in array<int[0]>` with runtime integer `d` equal to zero | Fail on division before testing membership |
| Set order | Given `type Inv is int where 1 / value > 0;`, test `0 in (int[0] \| Inv)` | True, the left operand suffices and the predicate is skipped |
| Condition order | Test the same string against `[len: 1, bytes: 3]` and `[bytes: 3, len: 1]` on `string` | Check bytes before length in both cases |
| Field order | Test `{ z: 1, a: 0 }` against a record with fields `a: int[1]` and `z: int` | Evaluate z then a, test a first and return false |
| Unconstrained float | Test `0.0 / 0.0 in float` and `0.0 / 0.0 in float[0.0..]` | True then false |
| Metadata and timers | Evaluate `odds { Timed::size == 2 }` and `odds { Timed::min == 2 }` separately | The size comparison is true with probability 1. Reject construction of the timed minimum. |
| Failed predicate | With `Inv` above, test `0 in (Inv \| int[0])` | Reject the known division by zero, the right operand cannot hide it |

## Conformance and limits

### Completed and incomplete checks

A core implementation must support core syntax and the reference rules, including [minimum static checks](#minimum-static-checks), [patterns](#pattern-syntax), [output](#output-evaluation) and [enumeration order](#supported-operations). Declare supported extensions and select the enabled subset before checking. A program combining extensions requires all of them. Disabled constructs receive `UnsupportedExtension` even in an untaken branch. A request to enable an unimplemented extension is a configuration failure, outside the source verdict.

| Outcome | Condition | May the executable run? |
| --- | --- | --- |
| Accept | All required checks succeed | Yes, in executable mode |
| Reject | A reference obligation fails and the primary diagnostic is determined | No |
| Incomplete | A required computation exceeds a resource limit before the verdict and any required primary diagnostic are established | No |

A declaration fragment has no entry requirement and cannot be executed. Neither an incomplete check nor rejection licenses running a partially checked module. If the verdict and primary diagnostic are already determined, optional analysis running out of resources cannot change them.

Document finite limits on decoding, recognition depth, proof computation, counting, enumeration, sampling and probability calculation. An incomplete check must report `ResourceLimit`, the operation and location, the exhausted resource and its configured limit when known. The absence of a reference evidence rule is `MissingEvidence` even if unlimited search could settle the question. Exceeding a limit while applying a prescribed rule gives no evidence about its answer. Never truncate a domain, silently drop paths, bias a distribution or infer emptiness from exhaustion. A runtime resource failure is an execution failure and leaves the prior static verdict unchanged.

### Optimization and observable behavior

Implementations may use stronger analyses for optimization and optional notes. They must reproduce the reference verdict and primary diagnostic. In particular, proving `x - x` equal to zero cannot authorize a rejected write. Even in an accepted program, replacing that subtraction by zero must preserve both required operand observations, their order and every possible failure.

For the same inputs and the same abstract choices and time observations, preserve the result, termination or failure, output bytes, evaluation order of observable effects, ownership transfers, pending charges, shared balances, deadlines and commit behavior. Do not evaluate a skipped operand, combine independent draws, resample a reused binding, remove an effectful membership test or introduce extra rounding. The random generator may vary if the specified joint distribution and independence are preserved. Localization cannot change the program, verdict or diagnostic code.

An unhandled runtime failure stops the entire program at the first failing operation, emits a diagnostic separately from normal output and terminates unsuccessfully. Retain completed effects and apply the specified no-commit rules. Do not retry, resume, substitute a default value or execute later statements. A successful `die` is a state transition and execution continues. Kakoi v0.4.0 has no catch construct or user-defined recovery handler.
