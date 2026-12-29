# Rust-inspired Kakoi portal and Kakoi Book design

> **Status: superseded.** This document records the first portal/Book design.
> Later reviewed work in PR #214 replaced the generator with checked-in static
> HTML, added the WebAssembly playground, moved the preview to compiler v0.4.0
> while retaining language edition v0.3.0, and added a release-only publication
> staging step. The PR body, `ROADMAP.md`, `site/README.md`, and the checked
> workflows describe the final implementation; the non-goals and file-level
> generator instructions below are historical.

## Intent

Rebuild the Kakoi documentation site around two connected experiences:

1. a concise language portal inspired by the information hierarchy of
   rust-lang.org; and
2. a detailed, sequential Kakoi Book inside Learn.

The portal must tell a new visitor what Kakoi is, why constrained values are
useful, and where to begin. The book must then teach the language from its
design philosophy through every fundamental type and the compiler's core
checking model. The result should feel recognizably Kakoi rather than visually
copying Rust.

## Why

The current site is technically sound but its Learn section is only an index,
a clock example, and a reservation example. It assumes that readers can jump
from those tutorials to the language specification. That leaves no continuous
path for readers who want to understand the language's mental model, basic
types, named types, constraints, and boundary behavior.

The requested site should work both as a public language homepage and as the
primary learning material for Kakoi.

## Goals

- Give the homepage the clear hierarchy of a language portal: global
  navigation, a large introduction, a prominent start action, a short version
  link, benefit sections, learning paths, and a useful footer.
- Make Learn a book with a visible reading order and enough detail to teach all
  fundamental Kakoi types and the language's design philosophy.
- Preserve the complete language specification, compiler reference, CLI
  reference, diagnostics, install guide, and version-qualified routes.
- Keep English and Japanese first-class and structurally paired.
- Keep source examples executable and covered by the existing walkthrough
  verification.
- Preserve static generation, local search, GitHub Pages project-path support,
  and offline-friendly output without adding a frontend framework.
- Use Kakoi's own visual identity: hermit-crab mark, ink, shell red-orange,
  ocean teal, and sand surfaces.
- Maintain accessible landmarks, heading structure, keyboard navigation,
  visible focus, zoom/reflow behavior, reduced-motion support, and usable touch
  targets.

## Non-goals

- Do not reproduce Rust's source text, illustrations, branding, or exact CSS.
- Do not add a playground, package registry, community portal, account system,
  or backend.
- Do not claim support for language features beyond compiler v0.3.0.
- Do not turn the language specification into the tutorial. The Book explains;
  the specification defines.
- Do not replace the Python/Pandoc static-site generator with a new framework.
- Do not publish or deploy the site as part of this change.

## Anti-goals

- A marketing-only homepage that leaves Learn nearly unchanged.
- One extremely long Learn page with no stable chapter URLs.
- A visual clone of rust-lang.org that hides Kakoi's own personality.
- Decorative interaction that makes documentation slower or harder to use.
- New prose that is not checked against the v0.3.0 language specification and
  current compiler behavior.

## Constraints found in the project

- `site/build.py` owns the page registry, bilingual labels, navigation,
  rendering, search indexes, versioned copies, and link validation.
- Every page in `PAGES` must have an English and Japanese source unless it is a
  generated complete reference route.
- Tests require stable bilingual routes, matching internal links, versioned
  copies, search entries, and executable tutorial snippets.
- The published and preview compiler versions remain distinct.
- The project standard language is English, while the website remains fully
  bilingual.
- The compiler's fundamental value types are `int`, fixed-width signed and
  unsigned integers, `float`, `rational`, `bool`, `char`, `string`, arrays,
  structs, enums, and `void` as a function result. Named types, constraints,
  policies, set expressions, and predicates are core parts of the model and
  must be taught explicitly.

## Approaches considered

### 1. Portal plus detailed Learn

Use a Rust-like top-level language portal and split Learn into many detailed
pages. This provides strong discovery and reference navigation but can make
Learn feel like a collection of topics rather than a coherent book.

### 2. Restyle the current routes

Keep the existing route structure and apply a new homepage and theme. This is
the lowest-risk implementation, but it does not satisfy the request for a
fine-grained Learn section.

### 3. Kakoi Book first

Make a sequential online book the center of the site. This gives the strongest
teaching experience, but by itself weakens the public language portal and the
parallel Install, Tools, and Reference entry points.

### Chosen approach: portal with a Book at its center

Combine approaches 1 and 3. The homepage and global navigation act as the
language portal. Learn is presented as one coherent Kakoi Book with chapters,
previous/next reading flow, a book-specific table of contents, and a learning
progression from first principles to advanced features. Install, Language,
Tools, Diagnostics, and Reference remain first-class portal destinations.

## Information architecture

### Global navigation

The wide header contains:

- Kakoi mark and wordmark
- Install
- Learn
- Language
- Tools
- Reference
- GitHub
- language switcher

Search remains available but is visually secondary to the global navigation.
On narrow screens, one semantic navigation tree collapses behind a native
button/popover pattern with a simple fallback. The current page is indicated
with `aria-current="page"` and a non-color-only visual marker.

### Homepage

The homepage uses the following sequence:

1. **Hero.** Large Kakoi name, a short original Japanese/English promise,
   primary “Get started” action, secondary “Read the Book” action, and compiler
   version link.
2. **Why Kakoi.** Three high-contrast columns:
   - put valid states in the type;
   - make boundary behavior explicit;
   - find unsupported writes before execution.
3. **See the model.** A compact clock example beside an explanation of
   `int[0..23] => wrap`, linking to the first Book chapter.
4. **Choose a path.** Install, read the Book, browse the language, or use the
   references.
5. **Explore Kakoi.** Constraint modeling, deterministic checking, native and
   interpreted execution, and exact/weighted modeling, limited to features
   actually available in v0.3.0.
6. **Project footer.** Documentation, project links, contributing/security,
   license, language switch, and edit/report links.

The homepage does not show the documentation chapter sidebar or on-page
outline.

### Learn landing page

The Learn landing page is the cover and table of contents for the Kakoi Book.
It explains who the Book is for, what compiler version it covers, how examples
are verified, and three reading modes:

- start from the beginning;
- learn by topic;
- jump to specification/reference material.

Chapters are grouped into parts and shown as linked cards/lists with concise
descriptions. The page also distinguishes tutorial guarantees from the formal
language specification.

### Kakoi Book structure

The initial Book has these stable chapters in both languages:

1. `learn/philosophy` — why invalid states belong in types; constraints versus
   runtime repair; declared types versus flow facts; what Kakoi chooses not to
   infer.
2. `learn/getting-started` — installation handoff, source files, `fn main`,
   checking, interpreting, native running, and reading diagnostics.
3. `learn/bindings-and-values` — literals, `let`, `var`, annotations,
   assignment, output, nominal identity, and `base`.
4. `learn/types` — type map and navigation to the type chapters.
5. `learn/numbers` — `int`, `i8`–`i64`, `u8`–`u64`, `float`, and `rational`,
   including arithmetic behavior and important differences.
6. `learn/bool-char-string` — booleans, Unicode scalar characters, strings,
   length/byte/character constraints, prefixes/suffixes, and patterns.
7. `learn/arrays-records-enums` — arrays, structs, enums, literal inference,
   component invariance, aggregate constraints, and weighted enum basics.
8. `learn/named-types` — nominal identity, explicit construction, refinement,
   conversion with `base`, and domain-oriented modeling.
9. `learn/constraints` — closed/open/stepped ranges, alternatives, `where`
   predicates, membership, and narrowing.
10. `learn/boundary-behavior` — strict, clamp, wrap, bounce, random, respawn,
    die, directional branches, and the rule that policies do not enlarge a
    valid domain.
11. `learn/control-flow` — conditions, short-circuit logic, blocks, finite
    loops, functions, parameters, returns, and recursion within documented
    support.
12. `learn/sets-and-sampling` — union/intersection/difference, metadata,
    enumeration, draws, counted draws, seeded replay, and weighted enums.
13. `learn/diagnostics` — constraint violations, missing evidence, wrong types,
    resource limits, source spans, narrowing fixes, and Japanese guidance.
14. `learn/reservation` — an end-to-end model using IDs, records, arrays,
    predicates, and rejected examples.
15. `learn/next-steps` — compiler tools, complete references, examples,
    conformance limits, and roadmap boundaries.

The existing clock material is absorbed into Getting Started. Existing clock
URLs remain as compatibility routes or redirects represented as generated
static pages, so published links do not break. The reservation route remains
stable.

Each chapter includes, where applicable:

- a short learning objective;
- one concept at a time;
- runnable source;
- expected output or diagnostic;
- an explanation of what the compiler knows;
- a common mistake;
- a small exercise;
- links to the next chapter and exact reference sections.

### Language and Tools portal pages

`Language` becomes a concise feature map: philosophy, types and constraints,
boundary behavior, static checking, execution, and limits. It links into both
Book explanations and exact specification anchors.

`Tools` becomes a dedicated route covering:

- `kakoi check`
- `kakoi run` and `--interpret`
- `kakoi build`
- `kakoi fmt`
- `kakoi repl`
- `kakoi explain`
- `kakoi doctor`

It remains an overview; exact flags stay in the CLI/compiler references.

## Visual system

### Character

The visual tone is direct, technical, and friendly. It uses large editorial
headings, flat color fields, strong rules, and generous whitespace. It avoids
generic SaaS cards, glass effects, excessive rounding, and decorative motion.

### Palette

CSS custom properties define a compact semantic system derived from Kakoi:

- **Ink:** near-black for the header, hero, and code surfaces.
- **Shell:** Kakoi red-orange for primary actions, active markers, and rules.
- **Ocean:** deep teal for the Why Kakoi section and explanatory surfaces.
- **Sand:** warm off-white for page backgrounds and quiet panels.
- **Foam:** pale mint/blue for selected navigation and callouts.

All text/background pairs must meet WCAG AA contrast. Focus uses a visible ring
that remains distinguishable in forced-colors mode.

### Typography

Use the system font stack only; no remote font dependency. Headings are heavy
and compact, body text has a comfortable line length, and code remains
monospaced. Fluid sizes use bounded `clamp()` values so browser zoom still
works.

### Layouts

- Homepage: full-width sections with a centered max-width inner grid.
- Portal pages: centered prose with optional feature grids.
- Book chapters: book table of contents, main article, and page outline on
  wide screens; a logical single-column order on narrow screens.
- Reference pages: retain the dense three-column documentation layout.

Use grid for page skeletons, flexbox for rows, intrinsic sizing, logical
properties, and overflow only where content actually needs scrolling.

## Interaction and accessibility

- Keep a skip link and one `<main>` landmark.
- Use native links, buttons, lists, headings, and form labels.
- Keep one semantic primary navigation tree at all sizes.
- Use `aria-current="page"` for active global and chapter links.
- Keep search keyboard-operable and announce result updates politely only when
  useful; search remains functional without visual animation.
- Make touch targets at least 24 CSS pixels and larger on coarse pointers.
- Respect `prefers-reduced-motion`; any motion is optional and limited to
  opacity/translation.
- Keep code blocks scrollable without clipping focus indicators.
- Do not rely on color alone for state.
- Keep the DOM order equal to the reading and tab order at every breakpoint.

## Generator and source changes

- Replace the flat `PAGES` tuple with page metadata that records route, label,
  global section, layout kind, and Book part. This avoids deriving navigation
  groups from tuple position.
- Generate global navigation separately from Book chapter navigation and
  reference navigation.
- Add a `tools` route and the new Learn chapter sources in both languages.
- Add a home-specific template structure rather than depending only on raw
  Markdown class wrappers.
- Keep Pandoc rendering and the existing link/search parsers.
- Extend search metadata so results retain chapter titles and stable anchors.
- Keep versioned output byte-equivalent apart from the version prefix rule.
- Keep static assets dependency-free. The existing mark remains the favicon
  and header image.

## Content correctness

- Treat `docs/language-specification.md` and `docs/compiler.md` as the sources
  of truth for v0.3.0 behavior.
- Reuse or adapt repository examples instead of inventing unsupported syntax.
- Add executable examples for each fundamental type category where practical.
- Extend `scripts/site_walkthrough.py` so important Book examples are checked
  in both languages and expected diagnostics remain intentional.
- Clearly label core behavior, extensions, compiler limits, and unavailable
  features.
- Never imply that `void` is a value type; teach it as absence of a function
  result.

## Compatibility and migration

- Preserve `/en/`, `/ja/`, Install, Language, Diagnostics, Reference, complete
  reference, CLI, and reservation URLs.
- Preserve the old clock route with a short compatibility page that points to
  Getting Started, unless the generator gains static redirect support with an
  equivalent accessible link.
- Keep old anchors when their source section still exists, or add compatibility
  anchors when moving content.
- Continue producing unversioned preview routes and `/v0.3.0/` routes.

## Verification

The implementation is complete when all of the following pass:

- the site builds for `/Kakoi/` and `/` bases;
- every route exists in English, Japanese, unversioned, and versioned form;
- internal links and fragments validate;
- current search and JavaScript tests pass with new Book queries added;
- walkthrough examples execute with the matching compiler;
- `python3 -B tests/docs_site.py -v` passes;
- `python3 -B tests/public_install.py -v` passes;
- the relevant repository check suite passes;
- manual keyboard checks cover the global menu, language switch, search,
  chapter navigation, code-copy buttons, and previous/next links;
- responsive checks cover narrow mobile, zoomed desktop, and long Japanese
  labels without horizontal page overflow;
- generated pages contain one h1, sequential heading levels, named navigation
  landmarks, visible focus, and meaningful current-page indicators.

## Builder calls left open

- Exact final marketing copy may be tuned while preserving the approved
  section intent.
- The builder may choose whether the narrow navigation uses a native popover
  with a small feature-detected fallback or an always-flowing disclosure, based
  on the project's no-dependency constraint and testability.
- The builder may consolidate a Book chapter if source truth proves that two
  chapters cannot be explained accurately in isolation, but must keep every
  listed topic and stable public route.
- Illustrations beyond the existing Kakoi mark and mascot are optional and are
  not required for this rebuild.
