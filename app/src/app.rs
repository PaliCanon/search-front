//! The service's shell around `SearchPage` (private): the HTML document
//! ([`shell`], server-rendered) and the app root ([`App`], what hydration
//! mounts), `AppShell`'s rail with this service's one Search entry, the
//! footer (handed to `SiteFooter`) carrying the release badge of the deploy
//! (`crate::release`), the theme and languages.
//!
//! It also writes the head. [`App`] writes a default title, the site's
//! name, and `SiteHead`: the share card every document carries.
//! `RouteHead`, rendered by the layout inside the router, writes the page's
//! head from the router's location. On `/`: the home's title and the
//! description in the render's language; then the canonical link, `og:url`
//! and the `WebSite` structured data when it is the home, or `noindex` when
//! it is a page of results (`?q=`). On any other path it writes nothing:
//! the not-found page writes its own.

use leptos::prelude::*;
use leptos_i18n::td_string;
#[cfg(feature = "ssr")]
use leptos_meta::{HashedStylesheet, MetaTags};
use leptos_meta::{Title, provide_meta_context};
use leptos_router::components::{Router, Routes};
use leptos_router::hooks::use_location;
use palicanon_ui_lib::{
    AppShell, IconName, NavEntry, NavList, NavSection, ShellAppearance, provide_language,
};
#[cfg(feature = "ssr")]
use palicanon_ui_lib::{HydrationRoot, language_attribute, theme_attribute};

use crate::catalogue::strings;
use crate::components::not_found::NotFoundPage;
use crate::components::site_footer::SiteFooter;
use crate::fragment::{SearchProvider, SearchRoutes};
use crate::page::is_home;
#[cfg(feature = "ssr")]
use crate::release::{ENV_META, ReleaseInfo, SHA_META};
use crate::search::site::SiteBackend;
use crate::seo::json_ld::{self, JsonLd};
use crate::seo::titles::HOME;
use crate::seo::{PageHead, SITE_NAME, SiteHead};

/// The HTML document around the app, rendered on the server. `data-theme`
/// and `lang` follow the request's cookies ([`theme_attribute`],
/// [`language_attribute`]), so the first paint never flashes the wrong
/// one. The stylesheet and the scripts are linked by their hashed names
/// (`hash-files` in `Cargo.toml`; the server reads the hash file
/// `cargo-leptos` writes), so a new build is never served from the
/// browser's cache and an old glue is never paired with a new wasm
/// (task 027). The app sits in ui-lib's [`HydrationRoot`] (`<div id="pc-app">`),
/// the one element of `<body>` the server renders, which the browser's
/// entry (`palicanon_ui_lib::hydrate`, in `lib.rs`) hydrates from: what
/// Cloudflare adds to `<body>` (a decoy link first, scripts after) stays
/// outside it (ui-lib 063). The deploy's release ([`ReleaseInfo::server`])
/// is provided to the app (the footer's badge) and written in `<head>` for
/// the browser.
#[cfg(feature = "ssr")]
pub fn shell(options: LeptosOptions) -> impl IntoView {
    document(options, ReleaseInfo::server().clone())
}

/// [`shell`] for a given release (a function of its argument, so a test
/// renders every case): `release` is provided to the app, written in
/// `<head>` as two plain metas ([`ENV_META`], [`SHA_META`]; the sha one
/// always, empty for a tag) and read back by the browser before it mounts.
#[cfg(feature = "ssr")]
fn document(options: LeptosOptions, release: ReleaseInfo) -> impl IntoView {
    provide_context(release.clone());
    view! {
        <!DOCTYPE html>
        <html lang=language_attribute() data-theme=theme_attribute()>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <meta name=ENV_META content=release.env />
                <meta name=SHA_META content=release.sha />
                <meta
                    name=crate::telemetry::ENV_META
                    content=crate::telemetry::server::environment()
                />
                <link rel="icon" href="/favicon.ico" />
                <AutoReload options=options.clone() />
                <HashedStylesheet id="leptos" options=options.clone() />
                <HydrationScripts options />
                <MetaTags />
            </head>
            <body>
                <HydrationRoot>
                    <App />
                </HydrationRoot>
            </body>
        </html>
    }
}

/// The app root: what hydration mounts, so it provides the page's one
/// language signal ([`provide_language`]; the server's shell already
/// set `<html lang>` from the very same resolution).
#[component]
pub fn App() -> impl IntoView {
    provide_language();
    provide_meta_context();
    view! {
        <Title text=SITE_NAME />
        <SiteHead />
        <Router>
            <Layout />
        </Router>
    }
}

/// The rail's entries: the services, Search (this one, the current entry on
/// `/`), Learn, Map, then Audio. The same four, in the same order and with
/// the same hrefs, as learn-pali's, vizualisation's and the audio site's
/// rails.
fn nav(current: Signal<String>) -> NavList {
    let t = strings();
    let sections = Signal::derive(move || {
        vec![NavSection {
            title: None,
            entries: vec![
                NavEntry {
                    label: td_string!(t.locale(), nav_search),
                    icon: IconName::Search,
                    href: "/",
                },
                NavEntry {
                    label: td_string!(t.locale(), nav_learn),
                    icon: IconName::BookOpen,
                    href: "https://learn.palicanon.app",
                },
                NavEntry {
                    label: td_string!(t.locale(), nav_map),
                    icon: IconName::Network,
                    href: "https://map.palicanon.app",
                },
                NavEntry {
                    label: td_string!(t.locale(), nav_audio),
                    // IconName::Motion (three lines of different lengths, as a
                    // level meter) stands in until ui-lib has a headphones icon.
                    icon: IconName::Motion,
                    href: "https://audio.palicanon.app",
                },
            ],
        }]
    });
    NavList::new(sections, current)
}

/// The shell around [`SearchPage`]: `AppShell`'s rail, theme and
/// languages, its routes (the search page at `/`), the footer under it,
/// carrying the build badge.
#[component]
fn Layout() -> impl IntoView {
    let location = use_location();
    view! {
        <RouteHead />
        <SearchProvider backend=SiteBackend::new()>
            <AppShell
                appearance=ShellAppearance::Editorial
                product_label=Some(
                    Signal::derive(move || td_string!(strings().locale(), nav_search).to_owned()),
                )
                nav=nav(location.pathname.into())
                footer=|| view! { <SiteFooter /> }
            >
                <Routes fallback=|| view! { <NotFoundPage /> }>
                    <SearchRoutes />
                </Routes>
            </AppShell>
        </SearchProvider>
    }
}

/// The head of the route: on `/`, [`PageHead`] with the home's title and
/// the description in the render's language, the canonical `/`, and
/// `noindex` when the URL asks a search ([`is_home`] says no); the
/// `WebSite` JSON-LD on the home only. On any other path, nothing (the
/// not-found page writes its own). It reads the router's location through
/// a memo and renders under a closure, so a search made in the browser
/// swaps the head. The query's text reaches no tag.
#[component]
fn RouteHead() -> impl IntoView {
    let location = use_location();
    // `Some(is the home)` on `/`, `None` elsewhere.
    let route =
        Memo::new(move |_| (location.pathname.get() == "/").then(|| location.query.with(is_home)));
    move || {
        route.get().map(|home| {
            let description = td_string!(strings().locale(), seo_description).to_owned();
            let json_ld =
                home.then(|| view! { <JsonLd json=json_ld::script(vec![json_ld::website()]) /> });
            view! {
                <PageHead title=HOME.to_owned() description path="/".to_owned() noindex=!home />
                {json_ld}
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use leptos_router::location::RequestUrl;

    use super::*;

    /// [`Layout`] as the server renders it for `path`, the language set, on
    /// a `main` deploy at `34c489c`.
    fn render_layout(language: palicanon_ui_lib::Language, path: &str) -> String {
        Owner::new().with(|| {
            palicanon_ui_lib::provide_language().set(language);
            provide_context(ReleaseInfo::from_vars(
                Some("main".to_owned()),
                Some("34c489c".to_owned()),
            ));
            provide_meta_context();
            provide_context(RequestUrl::new(path));
            view! {
                <Router>
                    <Layout />
                </Router>
            }
            .to_html()
        })
    }

    /// The four pages moved to palicanon.app: this app has no route for
    /// them any more (the server's 301 answers before it, `crate::moved`);
    /// reached here, each is the not-found page.
    #[test]
    fn the_moved_pages_are_not_routes_of_the_app() {
        use palicanon_ui_lib::Language;
        for path in ["/acknowledgements", "/terms", "/privacy", "/support"] {
            for language in Language::ALL {
                let html = render_layout(language, path);
                assert!(html.contains("Anattā"), "{path} {language:?}: {html}");
                assert!(html.contains("404"), "{path} {language:?}: {html}");
            }
        }
    }

    /// The rail lists the four services, Search, Learn, Map, Audio, in that
    /// order, labelled in each language; only Search (`/`) is current on the
    /// home, the other three are plain external links.
    #[tokio::test]
    async fn the_rail_lists_search_then_learn_then_map_then_audio() {
        use palicanon_ui_lib::Language;
        // The home spawns the search's resources: an executor, whichever
        // test runs first (harness::render_view does the same).
        let _ = any_spawner::Executor::init_tokio();
        for (language, labels) in [
            (Language::En, ["Search", "Learn", "Map", "Audio"]),
            (Language::Fr, ["Recherche", "Apprendre", "Carte", "Audio"]),
            (Language::Vi, ["Tìm kiếm", "Học", "Bản đồ", "Âm thanh"]),
        ] {
            let html = render_layout(language, "/");
            let at = |href: &str| {
                html.find(&format!(r#"href="{href}""#))
                    .unwrap_or_else(|| panic!("{href}: {html}"))
            };
            let search = at("/");
            let learn = at("https://learn.palicanon.app");
            let map = at("https://map.palicanon.app");
            let audio = at("https://audio.palicanon.app");
            assert!(
                search < learn && learn < map && map < audio,
                "{language:?}: {html}"
            );
            for label in labels {
                assert!(
                    html.contains(&format!(">{label}</span>")),
                    "{label}: {html}"
                );
            }
            for href in [
                "https://learn.palicanon.app",
                "https://map.palicanon.app",
                "https://audio.palicanon.app",
            ] {
                let open = html[..at(href)].rfind("<a").expect(&html);
                let close = open + html[open..].find('>').expect(&html);
                assert!(
                    !html[open..close].contains("aria-current"),
                    "{href}: {html}"
                );
            }
        }
    }

    /// No Legal anywhere: its old route is not a page.
    #[test]
    fn legal_is_not_a_page() {
        let html = render_layout(palicanon_ui_lib::Language::En, "/legal");
        assert!(!html.contains("Not found."), "{html}");
        // Should render the not-found page instead
        assert!(html.contains("Anattā"), "{html}");
    }

    /// The not-found page renders for unknown paths in all languages.
    #[test]
    fn unknown_path_renders_not_found_page() {
        use palicanon_ui_lib::Language;
        for language in Language::ALL {
            let html = render_layout(language, "/nimportequoi");
            // Should contain the title "Anattā"
            assert!(
                html.contains("Anattā"),
                "title missing in {language:?}: {html}"
            );
            // Should contain "404" eyebrow
            assert!(
                html.contains("404"),
                "404 eyebrow missing in {language:?}: {html}"
            );
            // Should contain a link to home
            assert!(
                html.contains(r#"href="/"#),
                "home link missing in {language:?}: {html}"
            );
            // Should NOT contain the old fallback text
            assert!(
                !html.contains("Not found."),
                "old fallback text present in {language:?}: {html}"
            );
        }
    }

    /// The not-found page renders the correct content in all languages.
    #[test]
    fn not_found_page_renders_in_all_languages() {
        use palicanon_ui_lib::Language;
        for language in Language::ALL {
            let html = render_layout(language, "/nimportequoi");
            // Should contain the title "Anattā" (as page title and in the h1)
            assert!(
                html.contains("Anattā"),
                "title missing in {language:?}: {html}"
            );
            // Should contain a link to home
            assert!(
                html.contains(r#"href="/"#),
                "home link missing in {language:?}: {html}"
            );
        }
    }

    /// Where the `<div …>` opened at `start` closes: the index of its
    /// matching `</div>` (the app's markup nests divs, never self-closes one).
    fn matching_div_close(html: &str, start: usize) -> usize {
        let mut depth = 0usize;
        let mut at = start;
        loop {
            let open = html[at..].find("<div").map(|i| at + i);
            let close = html[at..].find("</div>").map(|i| at + i).expect(html);
            match open {
                Some(open) if open < close => {
                    depth += 1;
                    at = open + 4;
                }
                _ => {
                    depth -= 1;
                    if depth == 0 {
                        return close;
                    }
                    at = close + 6;
                }
            }
        }
    }

    /// 027: with `hash-files` on, the shell links the stylesheet, the glue
    /// and the wasm by their hashed names (read from the hash file
    /// `cargo-leptos` writes), never by the bare ones: a deploy changes the
    /// names, so a browser's cached glue is never paired with a new wasm.
    /// The hash file here is a temporary one, named by an absolute path.
    #[tokio::test]
    async fn the_document_links_the_hashed_bundle_never_the_bare_names() {
        let _ = any_spawner::Executor::init_tokio();
        let hash_file = std::env::temp_dir().join("search-front-test-hash.txt");
        std::fs::write(&hash_file, "js: aaa111\nwasm: bbb222\ncss: ccc333\n").expect("hash file");
        let options = LeptosOptions::builder()
            .output_name("search-front")
            .hash_files(true)
            .hash_file(hash_file.to_string_lossy().as_ref().into())
            .build();
        let (server, output) = leptos_meta::ServerMetaContext::new();
        let body = Owner::new().with(|| {
            provide_context(RequestUrl::new("/"));
            provide_context(server);
            shell(options).to_html()
        });
        let html = futures::StreamExt::collect::<String>(
            output
                .inject_meta_context(futures::stream::iter([body]))
                .await,
        )
        .await;
        for hashed in [
            "/pkg/search-front.aaa111.js",
            "/pkg/search-front.bbb222.wasm",
            "/pkg/search-front.ccc333.css",
        ] {
            assert_eq!(html.matches(hashed).count(), 1, "{hashed}: {html}");
        }
        for bare in [
            "/pkg/search-front.js",
            "/pkg/search-front.css",
            "/pkg/search-front_bg.wasm",
            "/pkg/search-front.wasm",
        ] {
            assert!(!html.contains(bare), "{bare} is linked: {html}");
        }
    }

    /// 017 (ui-lib 063): the server's document wraps the app in ui-lib's
    /// hydration root, `<div id="pc-app">`, the one element of `<body>` it
    /// renders, which the browser's `palicanon_ui_lib::hydrate` starts
    /// from: the nodes Cloudflare adds to `<body>` (its decoy link first)
    /// then sit outside the app.
    #[test]
    fn the_shell_body_is_the_hydration_root_around_the_app() {
        let options = LeptosOptions::builder().output_name("search-front").build();
        let html = Owner::new().with(|| {
            provide_context(RequestUrl::new("/nimportequoi"));
            shell(options).to_html()
        });
        let body = html.find("<body>").expect(&html) + "<body>".len();
        let end = html.find("</body>").expect(&html);
        assert!(
            html[body..].starts_with(r#"<div id="pc-app">"#),
            "the root opens the body: {html}"
        );
        assert_eq!(
            matching_div_close(&html, body) + "</div>".len(),
            end,
            "the root closes the body: {html}"
        );
        let page = html.find(">Anattā</h1>").expect(&html);
        let footer = html.find("<footer").expect(&html);
        assert!(body < page && footer < end, "the app is inside: {html}");
    }

    /// The app layout has no screen-tall column wrapper; the footer is in
    /// the shell's footer slot. A short page fits the phone's screen.
    #[tokio::test]
    async fn the_layout_has_no_screen_tall_column_of_its_own() {
        let html = crate::page::harness::render_view(|| {
            provide_context(RequestUrl::new("/"));
            view! {
                <Router>
                    <Layout />
                </Router>
            }
        })
        .await;
        // The app's wrapper does not have min-h-dvh.
        assert!(
            !html.contains(r#"<div class="flex min-h-dvh flex-col">"#),
            "app layout must not have min-h-dvh wrapper: {html}"
        );
        // The footer is rendered inside the shell's footer slot, marked by mt-auto.
        let footer = html.find("<footer").expect(&html);
        let mt_auto = html.find(r#"<div class="mt-auto">"#).expect(&html);
        assert!(
            mt_auto < footer,
            "footer must be inside shell's footer slot (mt-auto): {html}"
        );
    }

    /// 044 (user, 2026-10-05): the release badge sits in the page footer
    /// only — one copy, after the page, inside `<footer>`; none on the
    /// shell's panel (the rail, the phone's top bar).
    #[tokio::test]
    async fn the_badge_sits_in_the_footer_after_the_page() {
        // The page holds a `Resource`: it renders through the page's async
        // harness, like the server does.
        let html = crate::page::harness::render_view(|| {
            provide_context(ReleaseInfo::from_vars(
                Some("main".to_owned()),
                Some("34c489c".to_owned()),
            ));
            provide_context(RequestUrl::new("/"));
            view! {
                <Router>
                    <Layout />
                </Router>
            }
        })
        .await;
        let badge = r#"title="main · 34c489c""#.to_owned();
        let page = html.find(r#"role="search""#).expect(&html);
        let footer = html.find("<footer").expect(&html);
        let copies: Vec<usize> = html.match_indices(&badge).map(|(i, _)| i).collect();
        assert_eq!(copies.len(), 1, "one badge, in the footer: {html}");
        assert!(copies[0] > page && copies[0] > footer, "{html}");
    }

    /// [`document`] as the server renders it on `/privacy` (the home
    /// spawns resources and needs an executor) for the given deploy
    /// variables.
    fn render_release(env: &str, sha: &str) -> String {
        let options = LeptosOptions::builder().output_name("search-front").build();
        let release = ReleaseInfo::from_vars(Some(env.to_owned()), Some(sha.to_owned()));
        Owner::new().with(|| {
            provide_context(RequestUrl::new("/privacy"));
            document(options, release).to_html()
        })
    }

    /// The `<meta name content>` of the document's head, as the server
    /// writes it.
    fn meta(name: &str, content: &str) -> String {
        format!(r#"<meta name="{name}" content="{content}">"#)
    }

    /// The document's `<head>` .. `</head>`.
    fn head(html: &str) -> &str {
        let start = html.find("<head>").expect(html);
        &html[start..start + html[start..].find("</head>").expect(html)]
    }

    /// The release's cases, the deploy's variables to the metas and the
    /// badge's title: a tag (no sha), `main`, a dispatched branch, a local
    /// run (a blank env drops a sha with it).
    const CASES: [(&str, &str, &str, &str, &str); 5] = [
        ("v0.1.8", "", "v0.1.8", "", "v0.1.8"),
        ("main", "34c489c", "main", "34c489c", "main · 34c489c"),
        ("feat/x", "34c489c", "feat/x", "34c489c", "feat/x · 34c489c"),
        ("", "", "dev", "", "dev"),
        ("  ", "34c489c", "dev", "", "dev"),
    ];

    /// The release is in the head as two metas, the env then the sha, both
    /// after the viewport meta, and nothing else of that family.
    #[test]
    fn the_head_carries_the_release_in_two_metas_after_the_viewport() {
        for (env, sha, want_env, want_sha, _) in CASES {
            let html = render_release(env, sha);
            let head = head(&html);
            let viewport = head.find(r#"name="viewport""#).expect(head);
            let env_at = head.find(&meta(ENV_META, want_env)).expect(head);
            let sha_at = head.find(&meta(SHA_META, want_sha)).expect(head);
            assert!(viewport < env_at && env_at < sha_at, "{env}: {head}");
            assert_eq!(
                head.matches(r#"name="search-release-"#).count(),
                2,
                "{head}"
            );
        }
    }

    /// A tag has no sha, and the sha meta is there all the same: the client
    /// tells "a tag" from "no metas" by its presence.
    #[test]
    fn a_tag_writes_the_sha_meta_empty() {
        let html = render_release("v0.1.8", "");
        assert!(
            head(&html).contains(r#"<meta name="search-release-sha" content="">"#),
            "{html}"
        );
    }

    /// The badge is rendered from the same value as the metas, on the
    /// whole document: a tag's has no sha and no separator, `main` and a
    /// branch have both, a local run is `dev`.
    #[test]
    fn the_footer_badge_shows_the_same_release() {
        for (env, sha, _, _, title) in CASES {
            let html = render_release(env, sha);
            let footer = html.find("<footer").expect(&html);
            let at = footer + html[footer..].find("title=").expect(&html);
            assert!(
                html[at..].starts_with(&format!(r#"title="{title}""#)),
                "{title}: {html}"
            );
            let nav = footer + html[footer..].find("<nav").expect(&html);
            if !sha.is_empty() && !env.trim().is_empty() {
                assert!(html[at..nav].contains(sha), "{html}");
            } else {
                assert!(!html[at..nav].contains('·'), "no separator: {html}");
            }
        }
    }
}
