# Documentation site source

`site/releases/VERSION/en` and `site/releases/VERSION/ja` contain paired, version-owned Markdown pages. Add a new route to `PAGES` and both label maps in `build.py`, then create the same relative `.md` path in each language. Give translated headings the same explicit `{#stable-id}`. The complete English language and compiler references are rendered directly from `docs/language-specification.md` and `docs/compiler.md`; their Japanese routes provide local summaries and a switch to the complete English text. Keep every documented release in `DOCUMENTED_RELEASES` so a new Pages artifact retains older URLs. The build rejects broken local links and missing language pages, emits one search index per language and publishes both the unversioned preview routes and stable versioned routes. Keep compiler release status distinct from the language edition. The project root renders the English overview directly, while `/ja/` remains available from the language switch. `assets/kakoi.svg` is copied as the site favicon and header mark.

Install Pandoc and build locally:

```sh
python3 -B site/build.py
```

The output in `site/_build` is ready for the GitHub Pages project path `/Kakoi/`, including the POSIX installer at `/Kakoi/install.sh`. To preview from the root of a local server instead, use:

```sh
python3 -B site/build.py --base / --output site/_build
python3 -m http.server --directory site/_build 8000
```

Open `http://localhost:8000/` for the English default or `/ja/` for Japanese. Build `kakoi-cli` before running `tests/docs_site.py`; the test executes the bilingual clock, reservation, diagnostic and language examples with `target/debug/kakoi`. The CI workflow does this with `/Kakoi/` and retains the output as a PR artifact. A separate workflow publishes a clearly marked development preview from `release/v0.3.0` after checking the built pages. Pull requests never deploy. When the stable `v0.3.0` GitHub release is published, that workflow checks out the exact tag, requires the compiler to report 0.3.0, rebuilds the same examples, and deploys release-qualified output without the preview status. Other tags and prereleases cannot deploy this site. `DOCUMENTED_VERSIONS` controls the version links; the selector stays hidden until it contains at least two documented compiler releases.

To reproduce the release-qualified render after the compiler version has been set to 0.3.0, run:

```sh
python3 -B site/build.py --output site/_build --published-version v0.3.0 --compiler target/debug/kakoi
```
