# Pages Release Qualification Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publish the qualified v0.3.0 documentation from the immutable compiler release while keeping the release branch site an accurate development preview.

**Architecture:** Add an explicit published-release build mode to the static site generator. The Pages workflow continues to deploy preview output from `release/v0.3.0`, but a stable `release.published` event checks out the protected tag, verifies the built compiler reports the same version, renders qualified output, and deploys only that checked artifact.

**Tech Stack:** Python 3.11+, unittest, GitHub Actions, Pandoc, Rust/Cargo

**Spec:** GitHub issue #165 and `ROADMAP.md#documentation-on-github-pages`

## Global Constraints

- PR base is `release/v0.3.0`.
- Compiler version and language edition remain separate values.
- Pull requests never deploy Pages.
- Preview output must continue to identify v0.3.0 as unreleased until publication.
- Published output must come from the exact stable tag and a compiler reporting v0.3.0.
- Versioned v0.3.0 routes remain available when the default route advances.
- No mutable remote content is consumed during the site build.

## Review Focus

- A prerelease or unrelated tag must never replace the public documentation.
- A compiler whose reported version differs from the requested site release must fail qualification.
- Preview builds must retain the preview banner and the v0.2.0 default entry.
- Qualified builds must remove every preview claim and make v0.3.0 the local default entry.
- Release deployment must keep Pages write permissions isolated to the deploy job.

---

### Task 1: Qualified site build mode

**Files:**
- Modify: `tests/docs_site.py`
- Modify: `site/build.py`

**Interfaces:**
- Consumes: `DOCUMENTED_RELEASES`, the built `kakoi` executable, and a requested `vX.Y.Z` release.
- Produces: `qualify_compiler(compiler: Path, version: str)`, `build(output: Path, base: str, published_version: str | None = None)`, and CLI options `--published-version` / `--compiler`.

- [ ] **Step 1: Write failing tests for qualified output, unknown releases, and compiler-version mismatch**
- [ ] **Step 2: Run `python3 -B tests/docs_site.py -v` and verify the new tests fail for missing release mode**
- [ ] **Step 3: Implement the minimal qualified build mode and compiler identity check**
- [ ] **Step 4: Run `python3 -B tests/docs_site.py -v` and verify all tests pass**
- [ ] **Step 5: Commit the tested generator change**

### Task 2: Exact release-triggered Pages deployment

**Files:**
- Modify: `scripts/check_workflows.py`
- Modify: `.github/workflows/pages-preview.yml`

**Interfaces:**
- Consumes: push events for `release/v0.3.0` and stable `release.published` events for tag `v0.3.0`.
- Produces: one read-only build job and one Pages-authorized deploy job using the checked artifact.

- [ ] **Step 1: Change workflow policy expectations first to require exact tag checkout, compiler qualification, and stable-release gating**
- [ ] **Step 2: Run `python3 -B scripts/check_workflows.py` and verify it fails against the preview-only workflow**
- [ ] **Step 3: Update the workflow with the minimal dual preview/release event behavior**
- [ ] **Step 4: Run `python3 -B scripts/check_workflows.py` and verify it passes**
- [ ] **Step 5: Commit the workflow gate**

### Task 3: Publication-neutral bilingual source and operator documentation

**Files:**
- Modify: `site/releases/v0.3.0/en/index.md`
- Modify: `site/releases/v0.3.0/ja/index.md`
- Modify: `site/releases/v0.3.0/en/setup.md`
- Modify: `site/releases/v0.3.0/ja/setup.md`
- Modify: `site/README.md`
- Modify: `tests/docs_site.py`

**Interfaces:**
- Consumes: preview/qualified status supplied by the generator.
- Produces: bilingual source that remains true before and after publication, with generated status as the only release-state claim.

- [ ] **Step 1: Add failing rendered-output assertions that reject stale development-only claims in qualified output**
- [ ] **Step 2: Run the focused documentation test and verify the stale claims fail**
- [ ] **Step 3: Rewrite the paired source paragraphs and document the publication path**
- [ ] **Step 4: Run documentation, public installer, workflow, and full Rust tests**
- [ ] **Step 5: Commit the documentation qualification**

### Task 4: Delivery

**Files:**
- Verify all changed files.

**Interfaces:**
- Consumes: the complete branch and repository CI policy.
- Produces: a pushed feature branch and PR closing #165.

- [ ] **Step 1: Run formatting, diff checks, documentation tests, workflow policy, public installer tests, and `cargo test --locked --workspace`**
- [ ] **Step 2: Review the complete diff against every #165 acceptance criterion**
- [ ] **Step 3: Push `feature/v030-pages-release` and open a PR against `release/v0.3.0`**
- [ ] **Step 4: Monitor every PR check to completion and fix any failure before handoff**
