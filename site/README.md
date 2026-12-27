# Documentation site source

`site/` is the deployable static website. English pages live under `site/en/`,
Japanese pages live under `site/ja/`, and every route owns its checked-in
`index.html`. Shared presentation and behavior live in `style.css` and
`src/site.ts`. There is no Markdown renderer or site generator.

Install the pinned TypeScript compiler and compile the browser script:

```sh
npm ci
npm run build:site
```

For development, start the Vite server instead:

```sh
npm run dev:site
```

Vite opens `http://127.0.0.1:5173/Kakoi/`. Saving HTML, CSS, JSON, or TypeScript
automatically reloads the page. Vite transforms `src/site.ts` directly, so a
manual TypeScript build is not needed while the server is running.

The compiler writes `site/assets/site.js`. GitHub Pages publishes `site/` directly.
Links use the `/Kakoi/` project prefix. For an exact local preview, expose the
site through a temporary `/Kakoi/` mount:

```sh
preview=$(mktemp -d)
ln -s "$PWD/site" "$preview/Kakoi"
python3 -m http.server --directory "$preview" 8000
```

Open `http://localhost:8000/Kakoi/`. Run `npm run check:site` to type-check
without writing output. Build `kakoi-cli` before running `tests/docs_site.py`;
the documentation test executes the bilingual examples against the local
compiler and validates the checked-in HTML links, structure, and v0.4.0 release
metadata.
