# Documentation site source

`site/` is the deployable static website. English pages live under `site/en/`,
Japanese pages live under `site/ja/`, and every route owns its checked-in
`index.html`. Shared presentation and behavior live in `style.css` and
`src/site.ts`. There is no Markdown renderer or site generator.

Install the pinned TypeScript compiler and the WebAssembly toolchain, then
compile the browser scripts and playground interpreter:

```sh
npm ci
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
npm run build:site
```

For development, start the Vite server instead:

```sh
npm run dev:site
```

Vite opens `http://127.0.0.1:5173/Kakoi/`. Saving HTML, CSS, JSON, or TypeScript
automatically reloads the page. Vite transforms `src/site.ts` directly, so a
manual TypeScript build is not needed while the server is running. After
changing `crates/playground` or `kakoi-core`, run `npm run build:playground`;
the development server reloads the regenerated WebAssembly automatically.

The TypeScript compiler writes browser modules under `site/assets/`, and
`wasm-bindgen` writes the playground module under `site/assets/wasm/`. GitHub
Pages builds these assets and stages `site/` through `scripts/prepare_site.py`.
Release-branch checks retain the development-preview banner. Merging into `main`
leaves the existing stable site live until the `v0.5.0` release is published.
Dispatch **Pages documentation** on `main` after publication; the gate checks
the published stable release and matching tag. Publication removes the banner, adds a static version selector to the
current pages, and snapshots all current routes and assets under `site/v0.5.0/`
in the staged artifact. The checked source is never rewritten by publication
staging, and the published `site/v0.3.0/` and `site/v0.4.0/` archives remain byte-for-byte intact.

`scripts/build_search_index.py` rebuilds the English and Japanese search data
from the checked HTML as part of `npm run build:site`. The `site/v0.3.0/` and
`site/v0.4.0/` directories are self-contained archives of published documentation;
do not regenerate them from the current pages or change their version-qualified
links and assets.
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
compiler and validates the checked-in HTML links, structure, independent
compiler/language versions, preview/release staging, and both versioned archives.
