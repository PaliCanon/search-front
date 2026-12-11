# search-front

The search interface of palicanon.app: one page — a search bar, the mode
chips (words · meaning · both), the results, desktop and phone — Leptos
(SSR + hydrate) on [`PaliCanon/ui-lib`](https://github.com/PaliCanon/ui-lib)
(never `ui-lab`). `?q=&mode=` in the URL, rendered on the server's first
paint: a shared link, or a plain `<form method="get">` submit, needs no
JavaScript to show the right results.

Search goes through the PaliCanon API (`api.palicanon.app`): the page's
only search path is the `search_passages` server function, which asks the
configured source on the server — the browser holds neither the mock nor
the token. Without the two variables below the service runs on the in-repo
mock (`app/src/search/mock.rs`), a few fixed hits.

## The probe and the moved pages

`GET /healthz` (and `HEAD`) answers `200`, `text/plain`, `ok`, with
`Cache-Control: no-store`, from an axum route before the Leptos ones: no page
is rendered, no source is asked. It sits behind the origin guard like every
route and is the one request that is not logged (a probe every few seconds is
no traffic).

Acknowledgements, Terms, Privacy and Support are pages of palicanon.app, not
of this site (`app/src/moved.rs`): the footer links to them in the current
language (`https://palicanon.app/privacy/`, `/fr/privacy/`, `/vi/privacy/`),
and `GET`/`HEAD` on `/acknowledgements`, `/terms`, `/privacy`, `/support`
(with or without a trailing slash) answer a `301` to the same page in the
visitor's language (ui-lib's `resolve_language`: cookie `pc_lang`, then
`Accept-Language`, then English), the query string dropped, with
`Cache-Control: no-cache` and `Vary: Cookie, Accept-Language`. Any other path
is the 404 page.

## Search engines

`/robots.txt` follows www's rule (`www/src/lib/seo/robots.ts`, copied in
`app/src/seo/robots.rs`): the search and AI-answer bots allowed, the
AI-training bots refused, everyone else allowed; it names the sitemap.
`/sitemap.xml` lists the home only, with its `x-default` alternate (the
language is negotiated on that one URL). Both answer `X-Robots-Tag: noindex`.

Every page's head carries the share card: `og:type` `website`,
`og:site_name` `PaliCanon Search`, `og:image` (`/og.png`, 1200 by 630), its
width, height and alt, and `twitter:card` `summary_large_image`. The home
(`/` without a query, whatever else the URL holds: `?passage=`, `?c=`,
`?mode=`) has the title `PaliCanon Search: search the Pāli Canon by words or
by meaning` (English in every language), the meta description in the
page's language, `<link rel="canonical">` to `/`, `og:title`,
`og:description`, `og:url`, and one `application/ld+json` script, the
site's `WebSite`, part of PaliCanon. A page of results (`/?q=...`) has the
same title and description, the robots `noindex` meta, no canonical, no
`og:url` and no structured data; the query reaches no tag. The not-found
page is `Anattā · PaliCanon Search`, a 404 with the robots `noindex` meta.
The head follows the router's location, so a search made in the browser
swaps it (`app/src/app.rs`, `RouteHead`; the pieces in `app/src/seo.rs`).

The share image is made from the card `scripts/og-card.html` by
`bash scripts/make-og.sh` (headless Chrome), re-run from the repository's
root; it overwrites `app/public/og.png`.

## Inside the PaliCanon app (task 021)

The PaliCanon app (Tauri, client side, offline) mounts Search under `/search`
in its own shell, beside Learn and the Map, and searches with its local
engine only, never the network. The crate has three build modes, never two
at once: `ssr` and `hydrate` (this site) and `csr` (the app, wasm32, no
server function, no endpoint, no token: `tests/csr_tree.rs` and
`BUNDLE_MODE=csr scripts/check-wasm-no-token.sh` guard it).

The public fragment is `search_front::fragment`: `SearchProvider` (the host's
[`SearchBackend`](app/src/search/backend.rs), required) and `SearchRoutes`
(one relative route the host mounts at the root or inside its own
`ParentRoute`). Its links come from the route that matched it
(`use_matched()`), its URL is its contract (`?q=` `?c=` `?mode=` `?passage=`),
and under `csr` a submit navigates in place. Its hidden dependencies (one
language signal, root-served `/lotus.png` and `/brand/*.svg`, one provider
per page, the host's ui-lib tag, external links opened outside the window)
are in `app/src/fragment.rs` and each tested. The site plugs
`SiteBackend` (today's server function); the mode dropdown is not rendered
while the backend's `meaning()` is false.

## Run it

```sh
# Toolchain with the wasm32 target, isolated from the system Rust:
export RUSTUP_HOME=$HOME/.rustup-pc/rustup CARGO_HOME=$HOME/.rustup-pc/cargo PATH=$HOME/.rustup-pc/cargo/bin:$PATH RUSTC_WRAPPER=sccache
# This service's own port (task 001): site 3101, live reload 4101.
LEPTOS_SITE_ADDR=127.0.0.1:3101 LEPTOS_RELOAD_PORT=4101 \
SEARCH_API_URL=https://api.palicanon.app \
SEARCH_API_TOKEN=$(security find-generic-password -a pali-canon-api -s pali-api-token-prod-site -w) \
cargo leptos watch
```

The real search needs both variables: the API's base URL and the site's
token, read from the macOS keychain in the same command (it is never
printed). Without the two (`cargo leptos watch` alone) the service runs on
the mock and emits `service.started` with `source.mock: true` at boot. One of them alone, or one that
is blank, stops the service at boot with an error naming the variable
(never its value). **No `.env` file, ever**: the token lives in the
keychain, and in the process's environment for as long as it runs.

It depends on `palicanon-ui-lib` by git (`tag = "v0.3.0"`), with a local
`[patch]` to `../ui-lib` (a worktree reaches it through the `wt/ui-lib`
symlink, same setup as `ui-lab`'s gallery) — a change spanning both
repositories is seen at once; a plain `cargo build` here (no patched
checkout beside it) falls back to the git branch.

The origin secret is required only on Cloud Run (`K_SERVICE` present, even
empty). Outside Cloud Run, including `LEPTOS_ENV=PROD` behind a private
Cloudflare tunnel, unset `ORIGIN_SECRET` means no origin check. A configured
value enables the guard on every host; a blank value always refuses startup.
Production still requires a real search source (`SEARCH_API_URL` and
`SEARCH_API_TOKEN`): relaxing the origin requirement never enables the mock.
Cloud Run is gone, so that branch is dead code: prod runs behind the tunnel.
Set `SEARCH_FRONT_DEPLOYMENT_ENV=production` for production log metadata on the tunnel host.

## Operational logs

The SSR binary writes one JSON object per line to stdout. The hydrated site
writes JSON to the local browser console. Both work without a collector or
backend; no log is sent over the network. These are structured application
logs with OpenTelemetry resource names, not an OTLP exporter.

Every event carries `service.namespace: palicanon`, `service.name: search`,
`service.version` (the deployed tag/ref used by the footer badge),
`service.commit`, `deployment.environment.name`, `runtime` (`server` or
`browser`), `timestamp`, `severity` and `event.name`. Release values come
from `SEARCH_FRONT_ENV` / `SEARCH_FRONT_SHA`; hydration reads the same head
metas. `SEARCH_FRONT_DEPLOYMENT_ENV` optionally sets the deployment environment
(letters, digits, `_` or `-`, at most 64 characters). Otherwise a Cloud Run
service ending in `-prod` selects `production`, any other service name is
`unknown`, and a local process uses `development`. The release tag is independent of it.

Events cover startup, graceful stop, bounded startup failures, HTTP summaries,
search results (count and duration only), typed API failures, language fallback,
origin refusals, server-function failures and panics. HTTP summaries use route
templates and a generated process-local request ID; duration ends when response
headers are ready. Origin refusals are sampled at most once per minute. HEAD
and unmatched routes, API successes and language fallback are DEBUG. Other
application events default to INFO or higher. `SEARCH_FRONT_LOG_LEVEL=DEBUG`
enables server detail; dependencies remain filtered out. The browser stays at
INFO. Queries, URLs, headers, tokens, upstream codes/messages, result text and
panic payloads are never included.

The CSR fragment leaves subscriber ownership to its host. A host may opt into
`search_front::telemetry::init_browser()` or supply its own subscriber. The
initializer preserves an existing subscriber and creates no persistent browser
identifier. Without release/environment metas, its identity is `unknown`.

## Checks

```sh
cargo fmt --all --check
leptosfmt --check .    # the view! macros (cargo install leptosfmt --locked)
cargo clippy -p search_front --features ssr --all-targets -- -D warnings
cargo clippy -p search_front --lib --features hydrate --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p search_front --no-default-features --features csr --target wasm32-unknown-unknown --all-targets -- -D warnings
cargo test -p search_front --features ssr
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p search_front --features ssr
cargo leptos build                  # Verify: the bundle, then the token check
scripts/check-wasm-no-token.sh      # the built .wasm/.js hold no SEARCH_API_TOKEN, no API client
```

The app's build (`csr`) has its own browser tests, in a headless Chrome
through `wasm-bindgen-test-runner` (the version of `Cargo.lock`'s
`wasm-bindgen`) and a chromedriver matching Chrome, and its own bundle
check (the same needles plus the site's endpoint `/api/search_passages`; an
empty or unknown `BUNDLE_MODE` is an error, only an unset one is the site; CI
checks both test bundles, the app checks its own bundle the same way):

```sh
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner CHROMEDRIVER=<chromedriver> \
  cargo test -p search_front --no-default-features --features csr \
  --target wasm32-unknown-unknown --test csr --test csr_mount
# the release document tests (same runner and chromedriver):
cargo test -p search_front --no-default-features --features csr --target wasm32-unknown-unknown --test release_document --test telemetry_browser
# the test binary's wasm-bindgen output holds the fragment and nothing of the server:
wasm-bindgen --target web --out-dir pkg-csr <target/wasm32-unknown-unknown/debug/deps/csr-*.wasm>
BUNDLE_MODE=csr PKG_DIR=pkg-csr scripts/check-wasm-no-token.sh
```

`scripts/check-wasm-no-token.sh [canary]` greps `target/site/pkg/*.wasm` and
`*.js` for `SEARCH_API_TOKEN`, `palicanon_api_client`, `MockSource`, the
mock's three sentinel queries (`__search_front_mock_*__`) and the canary
given as its argument (a token planted for the check); it exits 1 on a hit
and 2 when there is no bundle to check.

The same run in CI (`.github/workflows/ci.yml`), plus: `cargo check
--locked` on Rust 1.91 (the MSRV: the API client needs it), coverage, the
bundle check above, the deploy's own tests and `tofu fmt`/`validate`:

```sh
bash scripts/manifest-ref.test.sh      # the ref a manifest names for a git dependency
python3 scripts/check_workflows_test.py && python3 scripts/check_workflows.py
(cd infra && tofu fmt -check -recursive && tofu init -backend=false && tofu validate)
```

Functions stay under 50 lines (`clippy.toml`).

## Deploy

Prod runs on the user's server (ssh.lsh.tech, repository `Lsh0x/lsh-tech`,
stack `palicanon/prod`), behind a Cloudflare tunnel, at
`search.palicanon.app`. A `v*` tag runs `.github/workflows/deploy.yml`, which
builds the image and pushes it to GHCR (`ghcr.io/palicanon/search-front`, tags
`h-<content hash>` and the release tag; an image whose hash tag exists is not
rebuilt) and writes the digest to the run's summary. The stack pulls the image
**by digest**: it is updated from the summary by hand. A push to `main` runs CI
only. There is no dev environment, no Cloud Run, no Worker.

The image is built with **no credential** (`Dockerfile`): ui-lib and the API
client are COPYed as sibling checkouts, and `Cargo.lock` holds no git source.
CI's three checkouts (this repository, `ui-lib`, `api`) use a GitHub App token
(`.github/actions/siblings`); the repository secrets are `APP_ID` and
`APP_PRIVATE_KEY`. The GHCR push uses the job's `GITHUB_TOKEN`
(`packages: write`). The API token secret is in `infra/README.md`.

The footer badge reads `SEARCH_FRONT_ENV` and `SEARCH_FRONT_SHA` from the
container's environment (the stack's to set; unset, the badge reads `dev`); the image is identical across
refs (`app/tests/no_build_git.rs`: the build reads no git). A page whose metas
are missing shows `unknown` in the browser, a local run `dev`.
`scripts/rollout-check.sh URL` stays as a by-hand check of a running site (its
`--via-worker` mode is dead with the Worker).

## What it never holds

The API token in any file, the WASM or the HTML (it is read from the
environment at boot and stays on the server). Content, data or screens
beyond this one search page (that is `ui-lib`'s or the corpus's); AI/chat,
instant search, the dictionary popover, an in-app reader, pagination — out
of scope for v1 (requirements, session `search-front-001-v1`).
