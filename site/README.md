# Documentation site source

`site/content/en` and `site/content/ja` contain paired Markdown pages. Add a new route to `PAGES` and both label maps in `build.py`, then create the same relative `.md` path in each language. Give translated headings the same explicit `{#stable-id}`. The build rejects broken local links and missing language pages, emits one search index per language and publishes both the unversioned preview routes and stable `/v0.3.0/` routes. Keep compiler release status distinct from the language edition.

Install Pandoc and build locally:

```sh
python3 -B site/build.py
```

The output in `site/_build` is ready for the GitHub Pages project path `/Kakoi/`, including the POSIX installer at `/Kakoi/install.sh`. To preview from the root of a local server instead, use:

```sh
python3 -B site/build.py --base / --output site/_build
python3 -m http.server --directory site/_build 8000
```

Open `http://localhost:8000/en/` or `/ja/`. Build `kakoi-cli` before running `tests/docs_site.py`; the test executes the bilingual clock, reservation, diagnostic and language examples with `target/debug/kakoi`. The CI workflow does this with `/Kakoi/` and retains the output as a PR artifact. A separate workflow publishes a clearly marked development preview from `release/v0.3.0` after checking the built pages. Pull requests never deploy. The preview label remains until the matching compiler release and full documentation have been qualified. `DOCUMENTED_VERSIONS` controls the version links; the selector stays hidden until it contains at least two documented compiler releases.
