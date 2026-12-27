<div class="hero">

# Make invalid states visible.

Kakoi is a statically typed language built around constrained values. Put the rule in the type, then let the compiler track it through the program.

[Get started](/Kakoi/en/setup/){.button .primary} [Read the language reference](/Kakoi/en/reference/language/){.button}

</div>

<div class="feature-grid">

<section>

## Constraints are types {#constraints-are-types}

Express ranges, sets, string rules, arrays and cross-field predicates where values are declared. Kakoi checks every destination consistently.

</section>

<section>

## Explicit boundaries {#explicit-boundaries}

Choose strict rejection, clamping, wrapping, bouncing or another declared policy. Assignment remains `=`; type definitions use `is`.

</section>

<section>

## One reference, on this site {#one-reference}

Look up the complete grammar, language semantics, compiler behavior, diagnostics and CLI without leaving the documentation site.

</section>

</div>

## Start with a complete program {#start-with-a-complete-program}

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

[Learn Kakoi](/Kakoi/en/learn/){.text-link} or go directly to the [complete language specification](/Kakoi/en/reference/language/), [compiler reference](/Kakoi/en/reference/compiler/) and [CLI commands](/Kakoi/en/reference/cli/).

## Versioned documentation {#versioned-documentation}

This site documents compiler v0.3.0 against language edition v0.3.0. Executable examples are checked with the matching compiler revision before release-qualified pages are published. Compiler and language-edition versions are tracked separately.
