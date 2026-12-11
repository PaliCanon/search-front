//! What lets a search engine and a share card find the site:
//! `/robots.txt` and `/sitemap.xml` (map.palicanon.app and palicanon.app
//! do the same), and every page's head ([`PageHead`], [`SiteHead`], from
//! audio's `seo.rs`), rendered by `crate::app`'s `RouteHead` from the
//! router's location.
//!
//! robots.txt follows www's rule: the search and answer bots are allowed,
//! the bots that train models are refused, everyone else is allowed, and
//! the sitemap is named last (the lists are in `seo/robots.rs`).
//!
//! The site has one stable, indexable page: the home page. A search is a
//! query string on it (never listed), the legal pages are 301s to
//! palicanon.app (`crate::moved`, never listed). The page's language is
//! negotiated on that one URL (ui-lib's `resolve_language`: cookie
//! `pc_lang`, then `Accept-Language`), so its only alternate is
//! `x-default`: there is no per-language address to name. Both files ask
//! not to be indexed themselves (`X-Robots-Tag: noindex`).
//!
//! The page's head is built from the pieces here, for the site (`site`):
//! the document's title (`seo/titles.rs`: the home's sentence, any other
//! title with the site's name), the home's JSON-LD (`seo/json_ld.rs`: the
//! site's `WebSite`, part of PaliCanon, in one [`json_ld::JsonLd`] script)
//! and the share card on every page ([`SiteHead`]), its image
//! `app/public/og.png` (1200 by 630), made by `scripts/make-og.sh` from
//! the card `scripts/og-card.html`. The two files and their routes are the
//! server's (`ssr`).

pub(crate) mod json_ld;
#[cfg(feature = "ssr")]
pub(crate) mod robots;
pub(crate) mod titles;

use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};

#[cfg(feature = "ssr")]
use axum::http::header;
#[cfg(feature = "ssr")]
use axum::routing::get;

/// The site's public address, as the sitemap and robots.txt name it.
const SITE_URL: &str = "https://search.palicanon.app";

/// The site's name, as its titles and its `WebSite` node write it.
pub(crate) const SITE_NAME: &str = "PaliCanon Search";

/// The share image's alternative text (`og:image:alt`).
const OG_IMAGE_ALT: &str = "Search the Pāli Canon by words or by meaning.";

/// A page's title, description and canonical path, with their `og:*`
/// mirrors. Plain strings, worded in the language of the render.
///
/// The document's `<title>` is [`titles::document`] of the title (the
/// site's name appended, but on the home); `og:title` is the title alone
/// (`og:site_name` names the site). A page that asks not to be indexed
/// carries the robots `noindex` meta, no canonical link and no `og:url`.
#[component]
pub(crate) fn PageHead(
    /// The page's title: the `og:title`, and the document's title.
    title: String,
    /// The meta description and `og:description`.
    description: String,
    /// The canonical path, from the root, without a query.
    path: String,
    /// Asks a search engine not to index the page: the robots meta, no
    /// canonical link, no `og:url`.
    #[prop(optional)]
    noindex: bool,
) -> impl IntoView {
    let url = format!("{SITE_URL}{path}");
    let canonical = (!noindex).then(|| {
        view! {
            <Link rel="canonical" href=url.clone() />
            <Meta property="og:url" content=url />
        }
    });
    let robots = noindex.then(|| view! { <Meta name="robots" content="noindex" /> });
    view! {
        <Title text=titles::document(&title) />
        <Meta name="description" content=description.clone() />
        {canonical}
        {robots}
        <Meta property="og:title" content=title />
        <Meta property="og:description" content=description />
    }
}

/// What every page's head shares: the share card's type, site name and
/// image (`app/public/og.png`, 1200 by 630), and the large Twitter card.
#[component]
pub(crate) fn SiteHead() -> impl IntoView {
    view! {
        <Meta property="og:type" content="website" />
        <Meta property="og:site_name" content=SITE_NAME />
        <Meta property="og:image" content=format!("{SITE_URL}/og.png") />
        <Meta property="og:image:width" content="1200" />
        <Meta property="og:image:height" content="630" />
        <Meta property="og:image:alt" content=OG_IMAGE_ALT />
        <Meta name="twitter:card" content="summary_large_image" />
    }
}

/// The stable pages, by path: the home page only.
#[cfg(feature = "ssr")]
const PAGES: [&str; 1] = ["/"];

/// The sitemap: one `<url>` per page of [`PAGES`], with its `x-default`
/// alternate (the page that picks the visitor's language).
#[cfg(feature = "ssr")]
fn sitemap() -> String {
    use std::fmt::Write as _;

    let urls = PAGES.iter().fold(String::new(), |mut urls, path| {
        let _ = writeln!(
            urls,
            "  <url><loc>{SITE_URL}{path}</loc>\
             <xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"{SITE_URL}{path}\"/></url>"
        );
        urls
    });
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
         xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n{urls}</urlset>\n"
    )
}

/// The two routes, GET (and HEAD), answered before any page is rendered.
#[cfg(feature = "ssr")]
pub(crate) fn routes<S>() -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    axum::Router::new()
        .route(
            "/robots.txt",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                        (header::HeaderName::from_static("x-robots-tag"), "noindex"),
                    ],
                    robots::robots_txt(),
                )
            }),
        )
        .route(
            "/sitemap.xml",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "application/xml"),
                        (header::HeaderName::from_static("x-robots-tag"), "noindex"),
                    ],
                    sitemap(),
                )
            }),
        )
}

#[cfg(test)]
mod tests {
    /// `app/public/og.png` is a PNG of 1200 by 630, the size its tags
    /// announce (the IHDR's width and height, bytes 16 to 23, big endian).
    #[test]
    fn the_share_image_is_1200_by_630() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/public/og.png");
        let bytes = std::fs::read(path).unwrap_or_default();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{path} is no PNG");
        assert_eq!(bytes.get(12..16), Some(&b"IHDR"[..]), "{path}");
        let size = |at: usize| {
            bytes
                .get(at..at + 4)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        assert_eq!((size(16), size(20)), (Some(1200), Some(630)), "{path}");
    }
}
