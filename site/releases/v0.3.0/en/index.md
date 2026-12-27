<section class="hero" id="hero">
<div class="home-inner hero-grid">
<div class="hero-copy">

# Kakoi

Make invalid states visible. Kakoi is a statically typed language that puts value rules in types and follows them through the program.

<div class="hero-actions">

[Get started](/Kakoi/en/setup/){.button .primary} [Read the Book](/Kakoi/en/learn/){.button .secondary}

</div>
</div>

<p class="hero-version"><a class="version-link" href="https://github.com/Saku0512/Kakoi/releases">Compiler v0.3.0</a><br><span>Language edition v0.3.0</span></p>
</div>
</section>

<section class="why-kakoi" id="why-kakoi">
<div class="home-inner">

## Why Kakoi? {#why-kakoi-title}

<div class="why-grid">
<article class="why-item">

### Put valid states in the type

Ranges, character sets, string rules, arrays and relationships between fields live beside the values they describe.
</article>
<article class="why-item">

### Make boundaries explicit

Choose strict rejection, `clamp`, `wrap` or `bounce`. A type says both what it stores and how a failed write is handled.
</article>
<article class="why-item">

### Find unsupported writes early

The compiler follows possible values through branches and reports when a destination cannot be proven safe.
</article>
</div>
</div>
</section>

<section class="model-example" id="model-example">
<div class="home-inner model-grid">
<div>

## See the model

`Hour` accepts only 0 through 23. Adding one at 23 does not leave an invalid value behind: its declared `wrap` policy stores 0.

[Start with this program](/Kakoi/en/learn/getting-started/#first-program){.text-link}
</div>

```kakoi
type Hour is int[0..23] => wrap;

fn main() {
    var hour: Hour = 23;
    hour += 1;
    print(hour);  // 0
}
```
</div>
</section>

<section class="paths" id="choose-a-path">
<div class="home-inner">

## Choose a path {#choose-a-path-title}

<section class="path-grid">
<article class="path-item">

### Install

Prepare a supported host and check the complete toolchain.

[Install Kakoi](/Kakoi/en/setup/)
</article>
<article class="path-item">

### Learn

Read the Kakoi Book from design philosophy through constrained programs.

[Read the Book](/Kakoi/en/learn/)
</article>
<article class="path-item">

### Language

Browse the type model, boundary behavior and implementation limits.

[Explore the language](/Kakoi/en/language/)
</article>
<article class="path-item">

### Reference

Look up exact language, compiler, CLI and diagnostic behavior.

[Open the references](/Kakoi/en/reference/)
</article>
</section>
</div>
</section>

<section class="explore" id="explore-kakoi">
<div class="home-inner">

## Explore Kakoi {#explore-kakoi-title}

<div class="explore-grid">
<article><h3>Constraint modeling</h3><p>Build named domains from scalars, arrays, records, enums and predicates.</p></article>
<article><h3>Deterministic checking</h3><p>Use one documented checking model across targets, locales and optimization levels.</p></article>
<article><h3>Two execution paths</h3><p>Interpret a checked program or compile it through LLVM to a native artifact.</p></article>
<article><h3>Finite sets and draws</h3><p>Enumerate finite domains and replay random choices with an explicit seed.</p></article>
</div>
</div>
</section>
