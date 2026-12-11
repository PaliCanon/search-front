//! The home's structured data (JSON-LD): the site's `WebSite`, part of
//! PaliCanon, written as one graph a `<script>` holds safely.

use leptos::prelude::*;
use leptos_meta::Script;
use serde_json::{Value, json};

use super::{SITE_NAME, SITE_URL};

/// The site's `WebSite`, part of PaliCanon (`https://palicanon.app/`).
pub(crate) fn website() -> Value {
    json!({
        "@type": "WebSite",
        "name": SITE_NAME,
        "url": format!("{SITE_URL}/"),
        "isPartOf": {
            "@type": "WebSite",
            "name": "PaliCanon",
            "url": "https://palicanon.app/",
        },
    })
}

/// `nodes` as one JSON-LD graph (`@context` schema.org, `@graph` the
/// nodes), serialized, then every `<` written as its JSON escape
/// (`\u003c`): a string holding `</script>` cannot close the element.
pub(crate) fn script(nodes: Vec<Value>) -> String {
    let graph = json!({"@context": "https://schema.org", "@graph": Value::Array(nodes)});
    // A `Value` has string keys only: its serialization does not fail.
    serde_json::to_string(&graph)
        .unwrap_or_default()
        .replace('<', "\\u003c")
}

/// One `<script type="application/ld+json">` holding `json`, the text
/// [`script`] gave, written as it is (a script's text is not escaped).
#[component]
pub(crate) fn JsonLd(
    /// The graph's text, from [`script`].
    json: String,
) -> impl IntoView {
    view! { <Script type_="application/ld+json">{json}</Script> }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{script, website};

    const ALERT: &str = "</script><script>alert(1)</script>";

    /// A node whose text is `text`, as a page's description would carry it.
    fn described(text: &str) -> Value {
        json!({"@type": "WebPage", "name": "PaliCanon Search", "description": text})
    }

    #[test]
    fn website_is_part_of_palicanon() {
        assert_eq!(
            website(),
            json!({
                "@type": "WebSite",
                "name": "PaliCanon Search",
                "url": "https://search.palicanon.app/",
                "isPartOf": {
                    "@type": "WebSite",
                    "name": "PaliCanon",
                    "url": "https://palicanon.app/",
                },
            })
        );
    }

    #[test]
    fn script_wraps_the_graph_with_the_context() {
        let text = script(vec![website()]);
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        assert_eq!(
            parsed,
            json!({"@context": "https://schema.org", "@graph": [website()]})
        );
    }

    #[test]
    fn a_closing_script_tag_cannot_leave_the_element() {
        let node = described(ALERT);
        let text = script(vec![node.clone()]);
        assert!(!text.contains('<'), "a `<` is left in {text}");
        assert!(text.contains(r"\u003c/script>"), "no escaped tag in {text}");
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        assert_eq!(
            parsed,
            json!({"@context": "https://schema.org", "@graph": [node]})
        );
        assert_eq!(parsed["@graph"][0]["description"], ALERT);
    }

    #[test]
    fn quotes_and_ampersands_round_trip() {
        let blurb = r#"Tom & Jerry say "hi" and 'bye'"#;
        let node = described(blurb);
        let text = script(vec![node.clone()]);
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        assert_eq!(
            parsed,
            json!({"@context": "https://schema.org", "@graph": [node]})
        );
        assert_eq!(parsed["@graph"][0]["description"], blurb);
    }
}
