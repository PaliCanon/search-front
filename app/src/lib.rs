//! search-front: the PaliCanon search page, Leptos SSR + hydrate on
//! `palicanon-ui-lib`, and the same page as a fragment the PaliCanon app
//! mounts client side (`csr`).
//!
//! The site (`ssr`, `hydrate`) answers searches through the `search_passages`
//! server function ([`search::site::SiteBackend`]) behind
//! [`search::SearchSource`]: the mock (`search::mock::MockSource`,
//! server-only) or the real `/v1/search` client. The app (`csr`) mounts
//! [`fragment::SearchRoutes`] inside its own shell and plugs its own
//! [`search::backend::SearchBackend`] (a local engine, never the network);
//! its build holds no server function, no endpoint and no token.

// `AppShell`'s nested `Option<ViewFn>` / `hidden=move || …` markup builds a
// type deep enough that rustc's default query-depth limit can overflow
// computing its layout for an unrelated reason elsewhere in the crate
// (pre-existing in ui-lib; ui-lab's gallery hits the same ceiling, tasks
// 010/027). Raised defensively since this service uses `AppShell` too.
#![recursion_limit = "512"]

#[cfg(feature = "site")]
pub mod app;
#[cfg(feature = "ssr")]
pub mod boot;
mod catalogue;
mod components;
pub mod fragment;
mod highlight;
mod links;
#[cfg(feature = "site")]
mod moved;
#[cfg(feature = "ssr")]
pub mod origin;
pub(crate) mod page;
pub mod release;
#[cfg(feature = "ssr")]
pub mod router;
pub mod search;
#[cfg(feature = "site")]
mod seo;
pub mod telemetry;
pub mod ui;

/// Browser entry point: hydrate the server-rendered page from its root
/// (`<div id="pc-app">`, written by [`app::shell`]), not from `<body>`,
/// whose first child behind Cloudflare is an injected decoy link (ui-lib
/// 063); `<html>` then carries `data-hydrated`, which
/// `scripts/rollout-check.sh` reads. The release the server wrote in
/// `<head>` (two metas, task 028) is read first and provided to the app:
/// the footer's badge is the server's, never recomputed here.
#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use leptos::prelude::*;

    #[cfg(target_arch = "wasm32")]
    telemetry::init_browser();
    palicanon_ui_lib::hydrate(|| {
        provide_context(release::ReleaseInfo::from_document());
        view! { <app::App /> }
    });
}
