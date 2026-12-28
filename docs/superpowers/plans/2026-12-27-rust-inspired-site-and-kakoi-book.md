# Rust-inspired Kakoi Portal and Kakoi Book Implementation Plan

> **Status: superseded after completion.** This is the execution record for the
> original Python/Pandoc implementation. Later reviewed commits in PR #214
> converted the output to checked-in static HTML, added a WebAssembly playground,
> and introduced separate preview/release publication staging. Do not use the
> file lists or commands below for current maintenance; use `site/README.md`,
> `package.json`, and the checked documentation workflows instead.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild the bilingual Kakoi documentation as a Rust-inspired language portal whose Learn section is a complete, sequential Kakoi Book.

**Architecture:** Keep the dependency-free Python/Pandoc static generator, but replace the flat route tuple with typed page metadata and render three explicit layouts: portal home, Book, and reference documentation. Content remains version-owned bilingual Markdown; the generator produces global navigation, Book navigation, search indexes, compatibility routes, and version-prefixed copies from the same metadata.

**Tech Stack:** Python 3 standard library, Pandoc, semantic HTML5, modern CSS, vanilla JavaScript, `unittest`, the Kakoi compiler and existing walkthrough verifier.

**Spec:** `docs/superpowers/specs/2026-12-27-rust-inspired-site-and-kakoi-book-design.md`

## Global Constraints

- Preserve static generation, local search, `/Kakoi/` project-path support, `/` preview support, and version-qualified output without adding a frontend framework or runtime dependency.
- Keep English and Japanese structurally paired for every route.
- Treat `docs/language-specification.md` and `docs/compiler.md` as the source of truth for compiler/language v0.3.0 behavior.
- Preserve the existing home, Install, Language, Diagnostics, Reference, complete reference, CLI, clock, and reservation URLs.
- Use original Kakoi copy and branding; do not reproduce Rust source text, illustrations, branding, or exact CSS.
- Use only the existing Kakoi mark/mascot assets and system font stacks; no remote font or image dependency.
- Keep one main landmark, logical DOM/tab order, visible focus, 24 CSS pixel minimum targets, reduced-motion support, and WCAG AA text contrast.
- Keep unversioned preview routes and `/v0.3.0/` routes byte-equivalent except for their required URL prefixes and release status.
- Every user-visible claim and executable example must match the current compiler and documented v0.3.0 limits.

## File Structure

- `site/build.py` — page metadata, route lookup, global/Book/reference navigation, layout rendering, localization, versioned generation, search indexing, and link validation.
- `site/style.css` — Kakoi design tokens and the portal, Book, reference, navigation, search, code, responsive, reduced-motion, and forced-colors styles.
- `site/site.js` — copy buttons, search behavior, and the accessible narrow-screen global navigation disclosure.
- `site/releases/v0.3.0/{en,ja}/index.md` — portal homepage copy and content sections.
- `site/releases/v0.3.0/{en,ja}/learn.md` — Kakoi Book cover, reading modes, and table of contents.
- `site/releases/v0.3.0/{en,ja}/learn/*.md` — one paired source file per Book chapter plus the clock compatibility page.
- `site/releases/v0.3.0/{en,ja}/language.md` — concise language feature map.
- `site/releases/v0.3.0/{en,ja}/tools.md` — tool overview and links to exact CLI/compiler references.
- `site/releases/v0.3.0/{en,ja}/reference.md` — portal-facing reference directory.
- `scripts/site_walkthrough.py` — executable Book example and expected-diagnostic verification.
- `tests/docs_site.py` — generator, route, navigation, layout, accessibility-structure, search, versioning, and walkthrough integration tests.

## Review Focus

- `/Kakoi/` versus `/` bases: every generated asset, route, Book link, language switch, and search result stays inside the requested base; Task 1 adds explicit tests for both bases.
- Long Japanese navigation at 200% text zoom: the global navigation disclosure must prevent horizontal page overflow and keep every target reachable; Task 2 pins the semantic narrow-layout contract and Task 9 performs manual reflow checks.
- Version-prefixed Book routes: `/v0.3.0/{lang}/learn/.../` must never link back to an unversioned chapter; Tasks 1 and 4 add prefix-equivalence assertions.
- Existing inbound links: `/learn/clock/`, `/learn/reservation/`, and stable anchors must remain useful after content moves; Tasks 4, 5, and 7 test compatibility content and destinations.
- Bilingual examples and search: paired chapters must expose matching route targets and executable examples while Japanese queries find Japanese sections; Tasks 5–8 add parity/search tests and Task 9 verifies all runnable examples.

---

### Task 1: Typed Page Registry and Base-safe Routing

**Files:**
- Modify: `site/build.py`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Produces: `Page(route: str, en_label: str, ja_label: str, section: str, layout: str, book_part: str | None)` frozen dataclass.
- Produces: `PAGES: tuple[Page, ...]`, `page_for(route: str) -> Page`, `label(page: Page, lang: str) -> str`, and `routes() -> tuple[str, ...]`.
- Preserves: `page_source(content: Path, lang: str, route: str) -> Path` and `url(base: str, lang: str, route: str) -> str` signatures.

- [ ] **Step 1: Add failing page-registry tests**

Add `test_page_registry_has_unique_routes_and_explicit_layouts` asserting unique routes, both labels, known section/layout values, and `page_for("learn").layout == "book"`. Update existing loops to use `build.routes()` and assert `page_source` still resolves each route in both languages.

- [ ] **Step 2: Add failing base-path matrix test**

Add `test_every_internal_url_stays_inside_requested_base` that builds once with `/Kakoi/` and once with `/`, parses all local `href`/`src` values, permits fragment-only links, and asserts every other root-relative path begins with that build's base. Include root, `learn/clock`, `reference/language`, language switches, and search-index URLs.

- [ ] **Step 3: Run the focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_page_registry_has_unique_routes_and_explicit_layouts tests.docs_site.DocumentationSite.test_every_internal_url_stays_inside_requested_base -v`

Expected: FAIL because `Page`, `routes()`, and layout metadata do not exist.

- [ ] **Step 4: Implement the typed registry**

Add the frozen `Page` dataclass and convert the current route tuple/label maps to `PAGES`. Use `section` values `home`, `install`, `learn`, `language`, `tools`, and `reference`; use layout values `home`, `book`, and `docs`. Set `book_part=None` for non-Book and compatibility routes. Make every generator loop consume `Page` objects while `page_source` and `url` continue to accept route strings.

- [ ] **Step 5: Update count, neighbor, localization, and version tests to use routes**

Keep the current generated routes and output behavior unchanged in this task. `check()` must calculate its expected page count from `len(PAGES)`, and current/qualified-version equivalence must transform all internal asset and route prefixes exactly once.

- [ ] **Step 6: Run the full site test file**

Run: `python3 -B tests/docs_site.py -v`

Expected: all existing and new tests PASS.

- [ ] **Step 7: Commit**

```bash
git add site/build.py tests/docs_site.py
git commit -m "refactor: model documentation page metadata"
```

### Task 2: Global Navigation and Accessible Site Shell

**Files:**
- Modify: `site/build.py`
- Modify: `site/site.js`
- Modify: `site/style.css`
- Create: `site/releases/v0.3.0/en/tools.md`
- Create: `site/releases/v0.3.0/ja/tools.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Task 1 `Page`, `page_for`, `label`, and `routes`.
- Produces: `global_navigation(base: str, lang: str, current: Page) -> str`.
- Produces: DOM hooks `.menu-button`, `#global-links`, `.global-links`, and `.site-header[data-menu-open]` used by `site.js` and CSS.

- [ ] **Step 1: Add failing shell/navigation tests**

Add `test_global_navigation_is_one_semantic_tree` asserting every page contains one primary `<nav>`, one list with Install/Learn/Language/Tools/Reference/GitHub, a native `<button aria-controls="global-links" aria-expanded="false">`, exactly one `aria-current="page"` within the portal navigation when applicable, the language switch, a visible-label search control, and one `<main>`.

- [ ] **Step 2: Add failing JavaScript disclosure test**

Extend the Node test to create a minimal DOM fixture or export pure `setMenuState(button, header, open)` behavior. Assert it synchronizes `aria-expanded` and `data-menu-open`, and that the Escape handler closes without changing link order.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_global_navigation_is_one_semantic_tree tests.docs_site.DocumentationSite.test_search_client_matches_all_terms_and_limits_results -v`

Expected: FAIL because the menu button, Tools link, and disclosure behavior do not exist.

- [ ] **Step 4: Register Tools and implement `global_navigation` and the common shell**

Register the paired `/tools/` route with a minimal overview that links to the existing CLI and compiler references, so the new global destination is never broken. Render one primary navigation list at all sizes. Use the Kakoi mark and wordmark as the home link, add the six approved destinations, keep search and language switching separate with distinct landmark labels, and add non-color current-page text/border styling hooks. Do not duplicate the link list for mobile.

- [ ] **Step 5: Implement the disclosure behavior**

Export a small pure state helper for Node tests. In browsers, enhance the menu button only after script loads; toggle the existing list, close on Escape, and return focus to the button. With script disabled, links remain in normal document flow.

- [ ] **Step 6: Add the responsive shell CSS**

Introduce semantic design tokens on `:root`, logical properties, a wrapped wide header, a narrow disclosure layout, at least 24px interactive targets, `:focus-visible`, coarse-pointer sizing, and forced-colors current-page/focus fallbacks. Do not use visual `order` to diverge from DOM order.

- [ ] **Step 7: Run site and JavaScript tests**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS.

- [ ] **Step 8: Commit**

```bash
git add site/build.py site/site.js site/style.css site/releases/v0.3.0/en/tools.md site/releases/v0.3.0/ja/tools.md tests/docs_site.py
git commit -m "feat: add Kakoi portal navigation shell"
```

### Task 3: Kakoi Portal Homepage and Visual System

**Files:**
- Modify: `site/build.py`
- Modify: `site/style.css`
- Modify: `site/releases/v0.3.0/en/index.md`
- Modify: `site/releases/v0.3.0/ja/index.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Task 1 layout metadata and Task 2 shell.
- Produces: `render_home_layout(...) -> str` and home section classes `.hero`, `.why-kakoi`, `.model-example`, `.path-grid`, `.explore-grid`, `.portal-footer`.
- Produces: `portal_footer(base: str, lang: str, edit_url: str) -> str`, initially rendered by the home layout.

- [ ] **Step 1: Add failing homepage structure tests**

Add `test_homepage_is_a_portal_not_a_document_chapter` asserting no chapter/outline sidebar; one h1; primary Get Started and Read the Book links; a compiler version link; exactly three Why Kakoi items; the clock model snippet; four path links; Explore and project-footer sections; and paired stable section IDs in English/Japanese.

- [ ] **Step 2: Add failing theme-token test**

Add `test_styles_define_kakoi_tokens_and_accessibility_fallbacks` asserting `--ink`, `--shell`, `--ocean`, `--sand`, `--foam`, bounded `clamp(` typography, `prefers-reduced-motion`, `forced-colors`, and no remote `@import`/font URL.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_homepage_is_a_portal_not_a_document_chapter tests.docs_site.DocumentationSite.test_styles_define_kakoi_tokens_and_accessibility_fallbacks -v`

Expected: FAIL on missing portal sections/tokens.

- [ ] **Step 4: Split home rendering from documentation rendering**

Implement `render_home_layout` so the homepage bypasses chapter navigation, page outline, generic neighbors, and generic page footer while retaining the common header, preview/version context, one main landmark, search, language switch, and edit link. Add `portal_footer` with the essential documentation, repository, language, and edit destinations; Task 8 expands it with the full project/policy directory and applies it to every layout.

- [ ] **Step 5: Write paired portal homepage content**

Use original copy for Hero, Why Kakoi, the clock model, Choose a path, Explore Kakoi, and project links. Claims must be limited to v0.3.0 and the clock example must remain identical in both languages except prose.

- [ ] **Step 6: Complete the visual system**

Style full-width ink/ocean/sand sections with centered intrinsic grids, shell-colored rules/actions, system typography, square-to-subtly-rounded controls, scrollable code, and single-column mobile fallbacks. Avoid glass effects, large card radii, remote assets, and decorative motion.

- [ ] **Step 7: Build both bases and run site tests**

Run: `preview=$(mktemp -d) && python3 -B site/build.py --output "$preview/project" && python3 -B site/build.py --base / --output "$preview/root" && python3 -B tests/docs_site.py -v`

Expected: both builds and all tests PASS.

- [ ] **Step 8: Commit**

```bash
git add site/build.py site/style.css site/releases/v0.3.0/en/index.md site/releases/v0.3.0/ja/index.md tests/docs_site.py
git commit -m "feat: rebuild the Kakoi language homepage"
```

### Task 4: Kakoi Book Layout, Cover, and Compatibility Navigation

**Files:**
- Modify: `site/build.py`
- Modify: `site/style.css`
- Modify: `site/releases/v0.3.0/en/learn.md`
- Modify: `site/releases/v0.3.0/ja/learn.md`
- Create: `site/releases/v0.3.0/en/learn/getting-started.md`
- Create: `site/releases/v0.3.0/ja/learn/getting-started.md`
- Modify: `site/releases/v0.3.0/en/learn/clock.md`
- Modify: `site/releases/v0.3.0/ja/learn/clock.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Task 1 `Page.book_part` and Task 2 shell.
- Produces: `book_navigation(base: str, lang: str, current: Page) -> str` and Book part labels for `start`, `types`, `model`, `programs`, and `more`.
- Produces: Book layout hooks `.book-layout`, `.book-nav`, `.book-content`, `.book-outline`, `.book-part`.
- Produces: the stable `learn/getting-started` route seeded with the existing clock lesson.

- [ ] **Step 1: Add failing Book-layout tests**

Add `test_learn_is_a_book_with_grouped_navigation` asserting the Learn cover and current `learn/getting-started`/`learn/reservation` pages render a named Book navigation, grouped part headings, one current chapter, a separate on-page outline, and previous/next links derived only from listed Book pages.

- [ ] **Step 2: Add failing compatibility-route test**

Add `test_clock_route_remains_a_useful_compatibility_page` asserting `/learn/clock/` exists in both unversioned/versioned and English/Japanese output, links to the moved Getting Started destination, preserves `#source` and `#expected-result`, and never appears as a duplicate chapter in the Book table of contents.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_learn_is_a_book_with_grouped_navigation tests.docs_site.DocumentationSite.test_clock_route_remains_a_useful_compatibility_page -v`

Expected: FAIL on grouped Book navigation and compatibility behavior.

- [ ] **Step 4: Implement Book navigation and layout**

Generate Book groups from registry order and `book_part`; omit `book_part=None` compatibility routes. Render Book navigation before article content in DOM order, the page outline after the article landmark in markup only if it does not disturb reading order, and previous/next links from listed Book chapters.

- [ ] **Step 5: Rewrite the Learn cover**

Add audience/version/verification notes, three reading modes, and grouped chapter descriptions. Initially list Getting Started and Reservation; later tasks add the remaining approved chapters without changing the cover's structural contract.

- [ ] **Step 6: Move the clock lesson and create its compatibility page**

Register `learn/getting-started` in the `start` Book part and seed it with the complete existing clock lesson under `#first-program`, `#source`, and `#expected-result`. Rewrite `learn/clock` as a concise compatibility page that retains `#source` and `#expected-result`, links to `learn/getting-started/#first-program`, and includes the canonical source/result so old deep links remain useful.

- [ ] **Step 7: Style the Book layout**

Use a stable wide three-region grid and a single-column narrow layout. Keep navigation scrollable only when it exceeds the dynamic viewport, reserve scrollbar space, and preserve natural DOM/focus order.

- [ ] **Step 8: Run site tests**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS with all existing routes intact.

- [ ] **Step 9: Commit**

```bash
git add site/build.py site/style.css site/releases/v0.3.0/en/learn.md site/releases/v0.3.0/ja/learn.md site/releases/v0.3.0/en/learn/clock.md site/releases/v0.3.0/ja/learn/clock.md site/releases/v0.3.0/en/learn/getting-started.md site/releases/v0.3.0/ja/learn/getting-started.md tests/docs_site.py
git commit -m "feat: establish the Kakoi Book layout"
```

### Task 5: Book Part I — Philosophy and Fundamental Values

**Files:**
- Modify: `site/build.py`
- Create: `site/releases/v0.3.0/{en,ja}/learn/philosophy.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn/getting-started.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/bindings-and-values.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/types.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/numbers.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/bool-char-string.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn/clock.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Task 4 Book metadata/navigation.
- Produces: six paired Book routes with identical explicit heading IDs and matching internal route targets.

- [ ] **Step 1: Add failing foundational-content tests**

Add `test_book_foundations_cover_every_primitive_type` asserting the six paired routes exist and searchable content covers `int`, `i8/i16/i32/i64`, `u8/u16/u32/u64`, `float`, `rational`, `bool`, `char`, `string`, `array<T>`, `struct`, `enum`, and `void`. Assert `void` is described only as absence of a function result.

- [ ] **Step 2: Add failing chapter-contract tests**

For each new chapter, assert one h1, explicit stable h2/h3 IDs shared across languages, a learning objective, at least one source example where applicable, a common mistake, an exercise, a next-chapter link, and an exact reference link.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_book_foundations_cover_every_primitive_type tests.docs_site.DocumentationSite.test_book_chapter_contracts -v`

Expected: FAIL because routes/sources do not exist.

- [ ] **Step 4: Register the six chapters and update the Learn cover**

Order them exactly as the approved design. Put Philosophy, Getting Started, and Bindings and Values in `start`; put Types, Numbers, and Bool/Char/String in `types`. Preserve the clock compatibility links and anchors introduced in Task 4.

- [ ] **Step 5: Write Philosophy, Getting Started, and Bindings and Values**

Explain invalid states in types, constraints versus repair, declared versus flow types, conservative proof boundaries, source/main/check/run, `let`/`var`, annotations, nominal identity, constructors, and `base`. Keep executable blocks aligned between languages.

- [ ] **Step 6: Write Types, Numbers, and Bool/Char/String**

Use the specification's complete type table and document arbitrary/fixed-width integers, binary64 behavior, exact rationals, booleans, Unicode scalars, strings, and their relevant constraints. Link aggregate names forward rather than prematurely teaching their full rules.

- [ ] **Step 7: Verify paired structure and site output**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS; search indexes contain all primitive names in both language builds where their spelling is language-independent.

- [ ] **Step 8: Commit**

```bash
git add site/build.py site/releases/v0.3.0/en/learn site/releases/v0.3.0/ja/learn site/releases/v0.3.0/en/learn.md site/releases/v0.3.0/ja/learn.md tests/docs_site.py
git commit -m "docs: teach Kakoi philosophy and fundamental values"
```

### Task 6: Book Part II — Aggregates, Named Types, Constraints, and Policies

**Files:**
- Modify: `site/build.py`
- Create: `site/releases/v0.3.0/{en,ja}/learn/arrays-records-enums.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/named-types.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/constraints.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/boundary-behavior.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Task 4 Book chapter contract and Task 5 type vocabulary.
- Produces: four paired `model` Book chapters with stable reference anchors.

- [ ] **Step 1: Add failing modeling-content tests**

Add `test_book_models_constrained_domains` asserting the new routes and required concepts: literal inference/component invariance, struct field identity, enum variants/weights, nominal conversion with `base`, open/half-open/stepped ranges, alternatives, `where`, membership/narrowing, and every built-in action `strict`, `clamp`, `wrap`, `bounce`, `random`, `respawn`, `die`.

- [ ] **Step 2: Add policy-safety assertion**

Assert both languages include the rule that a boundary policy never enlarges the stored domain and that float/NaN directional limitations link to the exact reference instead of being oversimplified.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_book_models_constrained_domains -v`

Expected: FAIL on missing routes/concepts.

- [ ] **Step 4: Register and write aggregate/named-type chapters**

Use the approved order. Teach array length/unique/sorted constraints, record predicates, enums and weights, aggregate invariance, distinct nominal identities, refinements, constructors, and explicit outer-name removal.

- [ ] **Step 5: Write constraints and boundary-behavior chapters**

Teach interval delimiters, omissions, alternatives, stride, string/array constraints, predicates, membership evidence, strict writes, directional policies, reset/random/die behavior, and custom branch boundaries. Mark extension-only material and limitations explicitly.

- [ ] **Step 6: Run site tests and link validation**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS with versioned links pointing to versioned Book/reference targets.

- [ ] **Step 7: Commit**

```bash
git add site/build.py site/releases/v0.3.0/en/learn site/releases/v0.3.0/ja/learn site/releases/v0.3.0/en/learn.md site/releases/v0.3.0/ja/learn.md tests/docs_site.py
git commit -m "docs: teach Kakoi domain modeling"
```

### Task 7: Book Part III — Programs, Sampling, Diagnostics, and Applied Model

**Files:**
- Modify: `site/build.py`
- Create: `site/releases/v0.3.0/{en,ja}/learn/control-flow.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/sets-and-sampling.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/diagnostics.md`
- Create: `site/releases/v0.3.0/{en,ja}/learn/next-steps.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn/reservation.md`
- Modify: `site/releases/v0.3.0/{en,ja}/learn.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: Tasks 5–6 teaching vocabulary and Task 4 Book navigation.
- Produces: final five chapters, completing the approved 15-chapter Book.

- [ ] **Step 1: Add failing completion tests**

Add `test_book_has_the_approved_fifteen_chapters_in_order` asserting exact routes and Book order. Add concept assertions for short-circuit control, finite loops, functions/returns/recursion limits, set operators/metadata/enumeration, draws/counted draws/seeds/weights, diagnostic distinctions, the reservation model, and next-step reference boundaries.

- [ ] **Step 2: Add reservation compatibility assertions**

Assert the existing reservation URL and anchors remain, all accepted/rejected example links remain reachable, and the chapter appears exactly once in Book navigation and previous/next order.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_book_has_the_approved_fifteen_chapters_in_order tests.docs_site.DocumentationSite.test_reservation_route_remains_in_the_book -v`

Expected: FAIL on missing chapters/order.

- [ ] **Step 4: Register and write Control Flow and Sets/Sampling**

Cover supported blocks, conditions, `&&`/`||`, finite `for`, calls, returns, recursion, unions/intersections/difference, metadata, deterministic enumeration order, direct and counted draws, seed replay, and weighted enum scope. Link detailed probability/lifetime extensions to references rather than presenting them as beginner core.

- [ ] **Step 5: Write Diagnostics, revise Reservation, and write Next Steps**

Explain `ConstraintViolation`, `MissingEvidence`, `WrongType`, and resource limits with fixes; expand the reservation chapter into the applied capstone; end with Tools, complete references, examples, conformance limits, and roadmap boundaries.

- [ ] **Step 6: Run site tests and inspect generated Book order**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS and exactly 15 listed Book chapters per language/version.

- [ ] **Step 7: Commit**

```bash
git add site/build.py site/releases/v0.3.0/en/learn site/releases/v0.3.0/ja/learn site/releases/v0.3.0/en/learn.md site/releases/v0.3.0/ja/learn.md tests/docs_site.py
git commit -m "docs: complete the Kakoi Book"
```

### Task 8: Language, Tools, Reference Directory, and Portal Footer

**Files:**
- Modify: `site/build.py`
- Modify: `site/style.css`
- Modify: `site/releases/v0.3.0/en/tools.md`
- Modify: `site/releases/v0.3.0/ja/tools.md`
- Modify: `site/releases/v0.3.0/en/language.md`
- Modify: `site/releases/v0.3.0/ja/language.md`
- Modify: `site/releases/v0.3.0/en/reference.md`
- Modify: `site/releases/v0.3.0/ja/reference.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: all Book routes, current complete reference routes, the Task 2 `/tools/` route, and Task 3 `portal_footer`.
- Produces: the complete Tools overview and full shared portal footer on every layout.

- [ ] **Step 1: Add failing portal-directory tests**

Add `test_language_tools_and_reference_are_distinct_portal_destinations` asserting Language links to Book concepts and specification anchors; Tools covers `check`, `run --interpret`, `build`, `fmt`, `repl`, `explain`, and `doctor`; Reference links to language/compiler/CLI/diagnostics; and no overview duplicates the full reference text.

- [ ] **Step 2: Add failing footer test**

Add `test_portal_footer_has_project_and_policy_links` asserting documentation, repository, releases, contribution, security, license, language switch, and edit links with consistent accessible names in each language.

- [ ] **Step 3: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_language_tools_and_reference_are_distinct_portal_destinations tests.docs_site.DocumentationSite.test_portal_footer_has_project_and_policy_links -v`

Expected: FAIL on missing Tools route/footer sections.

- [ ] **Step 4: Expand Tools into the complete portal overview**

Expand the paired overview pages created in Task 2. Give each command a purpose and a link to exact flags in CLI/compiler reference; do not invent editor integrations or package-management claims.

- [ ] **Step 5: Rewrite Language and Reference directories**

Language becomes a concise map of philosophy, types, constraints, policies, checking, execution, and limits. Reference distinguishes explanatory Book chapters from normative/complete references and diagnostics.

- [ ] **Step 6: Implement and style the portal footer**

Render the shared project footer on home, portal directories, Book chapters, and references without duplicating `<main>` or navigation names. Keep edit links contextual and project/policy links stable.

- [ ] **Step 7: Run site tests**

Run: `python3 -B tests/docs_site.py -v`

Expected: PASS.

- [ ] **Step 8: Commit**

```bash
git add site/build.py site/style.css site/releases/v0.3.0/en site/releases/v0.3.0/ja tests/docs_site.py
git commit -m "feat: complete the Kakoi documentation portal"
```

### Task 9: Executable Walkthrough, Structural Accessibility, and Final Verification

**Files:**
- Modify: `scripts/site_walkthrough.py`
- Modify: `tests/docs_site.py`
- Modify: Book Markdown sources only if verification exposes incorrect examples or headings.

**Interfaces:**
- Consumes: final route registry and all bilingual Book sources.
- Produces: walkthrough coverage for the Book's representative accepted programs and intentional diagnostic examples.

- [ ] **Step 1: Add failing walkthrough coverage test**

Extend `test_bilingual_tutorials_run_with_matching_compiler` to require verified examples from Getting Started, Numbers, Bool/Char/String, Aggregates, Constraints, Boundary Behavior, Control Flow, Sets/Sampling, Diagnostics, and Reservation in both languages. Require identical fenced Kakoi/shell program bodies where the prose claims the same execution.

- [ ] **Step 2: Add failing structural-accessibility test**

Add `test_every_generated_page_has_a_valid_document_outline` parsing every HTML page and asserting one non-empty title, correct `lang`, one main, one h1, no skipped heading levels, all images with `alt`, distinct nav labels, one skip link, current-page indication where relevant, and no positive tabindex.

- [ ] **Step 3: Add failing final search/version regression test**

Assert Japanese and English searches find `rational`, `where`, `MissingEvidence`, `wrap`, and the reservation chapter; assert every result URL is correctly version-prefixed in versioned indexes; and assert all 15 Book routes exist under all four language/version combinations.

- [ ] **Step 4: Run focused tests and verify failure**

Run: `python3 -B -m unittest tests.docs_site.DocumentationSite.test_bilingual_tutorials_run_with_matching_compiler tests.docs_site.DocumentationSite.test_every_generated_page_has_a_valid_document_outline tests.docs_site.DocumentationSite.test_final_book_search_and_version_matrix -v`

Expected: FAIL until walkthrough inventory and any structural issues are completed.

- [ ] **Step 5: Extend `site_walkthrough.py`**

Add explicit source/expected-output or source/expected-diagnostic cases, reusing the compiler invocation helpers already present. Keep example extraction deterministic and fail with chapter/language context.

- [ ] **Step 6: Fix only verified content/structure defects**

Correct examples, translated heading levels, missing alt text, search text, or internal links exposed by the new tests. Do not add new language claims during cleanup.

- [ ] **Step 7: Run automated site verification**

Run:

```bash
cargo build --locked -p kakoi-cli
python3 -B tests/docs_site.py -v
python3 -B tests/public_install.py -v
```

Expected: all commands PASS.

- [ ] **Step 8: Build both URL bases and run repository formatting checks**

Run:

```bash
preview=$(mktemp -d)
python3 -B site/build.py --output "$preview/project"
python3 -B site/build.py --base / --output "$preview/root"
cargo fmt --all -- --check
git diff --check
```

Expected: both builds complete; formatting/diff checks produce no errors.

- [ ] **Step 9: Manually verify interaction and reflow**

Serve the root-base build and check desktop, narrow mobile, and 200% zoom: global menu, language switch, search, Book navigation, copy buttons, previous/next links, long Japanese labels, keyboard focus, Escape close, reduced motion, and absence of horizontal page overflow.

- [ ] **Step 10: Run the Modern Web Guidance cross-check**

Confirm the implementation applies the retrieved navbar, CSS layout, responsive design, accessibility, and CSS architecture guidance: semantic single-tree navigation, intrinsic grid/flex layout, bounded fluid typography, design tokens, logical properties, focus/forced-colors support, and no visual/DOM order mismatch.

- [ ] **Step 11: Commit**

```bash
git add scripts/site_walkthrough.py tests/docs_site.py site/releases/v0.3.0/en site/releases/v0.3.0/ja
git commit -m "test: verify the complete Kakoi Book site"
```

- [ ] **Step 12: Record final status**

Run: `git status --short --branch && git log --oneline -10`

Expected: clean worktree on the feature branch with the design, plan, implementation, content, and verification commits visible.
