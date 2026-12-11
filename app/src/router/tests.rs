//! The real router, bound on a local port and asked over raw TCP: the
//! statuses and headers the page's outcomes call for, the token that never
//! leaves the server, the server function's route and its body limit
//! (task 005, slice 7).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use leptos::prelude::LeptosOptions;

use super::router;
use crate::origin::{ORIGIN_HEADER, Origin, OriginSecret};
use crate::page::harness::exclusive;
use crate::search::mock::{COLD_QUERY, ERROR_QUERY, MockSource, RATE_LIMITED_QUERY};
use crate::search::real::{ApiToken, RealSource};
use crate::search::source::Source;
use crate::search::test_support::{MockApi, Reply};

/// A token no real one looks like: it must be in no byte the browser gets.
const CANARY: &str = "pc_canary_router_7f3a91";

/// What came back over the wire: the status line, the headers (names in
/// lower case) and the body as text.
struct Http {
    status: Option<u16>,
    headers: Vec<(String, String)>,
    body: String,
}

impl Http {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The whole response as text, for "this appears nowhere" checks.
    fn everything(&self) -> String {
        let headers: Vec<String> = self
            .headers
            .iter()
            .map(|(n, v)| format!("{n}: {v}"))
            .collect();
        format!("{}\n{}", headers.join("\n"), self.body)
    }
}

/// Reads a response out of the bytes the server sent.
fn parse(raw: &[u8]) -> Http {
    let text = String::from_utf8_lossy(raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok());
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    Http {
        status,
        headers,
        body: body.to_owned(),
    }
}

/// Sends `request` (an HTTP/1.0 one: the server closes after its answer, so
/// the body is not chunked) and reads until the server closes. The request
/// is written from another thread: a server that rejects a body early may
/// close before it has read all of it.
async fn send(addr: SocketAddr, request: Vec<u8>) -> Http {
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(addr).expect("connect to the router");
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .expect("a read timeout");
        let mut writer = stream.try_clone().expect("a second handle");
        let writing = std::thread::spawn(move || {
            let _ = writer.write_all(&request);
        });
        let mut raw = Vec::new();
        // A reset after a partial answer keeps what was read.
        let _ = stream.read_to_end(&mut raw);
        let _ = writing.join();
        parse(&raw)
    })
    .await
    .expect("the client thread")
}

/// `GET path`.
async fn get(addr: SocketAddr, path: &str) -> Http {
    let request = format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n");
    send(addr, request.into_bytes()).await
}

/// `POST path` with a body of the given content type.
async fn post_typed(addr: SocketAddr, path: &str, content_type: &str, body: &str) -> Http {
    let request = format!(
        "POST {path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: {content_type}\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    send(addr, request.into_bytes()).await
}

/// `POST path` with a form body, as the browser's server-function call does.
async fn post_form(addr: SocketAddr, path: &str, body: &str) -> Http {
    post_typed(addr, path, "application/x-www-form-urlencoded", body).await
}

/// Header lines, each ending in CRLF.
fn header_lines(headers: &[(&str, &str)]) -> String {
    use std::fmt::Write as _;
    headers
        .iter()
        .fold(String::new(), |mut lines, (name, value)| {
            let _ = write!(lines, "{name}: {value}\r\n");
            lines
        })
}

/// `GET path` carrying `headers` (name, value), repeated names allowed.
async fn get_with(addr: SocketAddr, path: &str, headers: &[(&str, &str)]) -> Http {
    let extra = header_lines(headers);
    let request = format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n{extra}\r\n");
    send(addr, request.into_bytes()).await
}

/// `POST path` with a form body and `headers`.
async fn post_form_with(
    addr: SocketAddr,
    path: &str,
    body: &str,
    headers: &[(&str, &str)],
) -> Http {
    let extra = header_lines(headers);
    let request = format!(
        "POST {path} HTTP/1.0\r\nHost: localhost\r\n{extra}\
         Content-Type: application/x-www-form-urlencoded\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    send(addr, request.into_bytes()).await
}

/// The router over `source`, serving on a free local port of this runtime.
async fn serve(source: Source) -> SocketAddr {
    serve_with(source, Origin::Open).await
}

/// The router over `source` and `origin`.
async fn serve_with(source: Source, origin: Origin) -> SocketAddr {
    // The site root holds `app/public`, as cargo-leptos copies it there
    // (`assets-dir`): the static files are served as in production.
    let options = LeptosOptions::builder()
        .output_name("search-front")
        .site_root(concat!(env!("CARGO_MANIFEST_DIR"), "/public"))
        .build();
    let app = router(options, Arc::new(source), origin);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a free local port");
    let addr = listener.local_addr().expect("a bound address");
    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service())
            .await
            .expect("the router serves");
    });
    addr
}

/// A source on the mock API, holding the canary as its token.
fn real(api: &MockApi) -> Source {
    Source::Real(RealSource::new(
        api.url(),
        ApiToken::new(CANARY),
        Duration::from_secs(10),
    ))
}

/// The mock source's server.
async fn mock_server() -> SocketAddr {
    serve(Source::Mock(MockSource)).await
}

/// A form body for the server function.
fn form(q: &str) -> String {
    format!("q={q}&lang=en&mode=both&collection=all")
}

// The guard serialises the renders of the test binary (the page's harness
// takes the same lock); it is held across the awaits on purpose.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn each_outcome_has_its_status_and_a_retry_after() {
    let _one = exclusive();
    let addr = mock_server().await;
    let cold = get(addr, &format!("/?q={COLD_QUERY}")).await;
    assert_eq!(cold.status, Some(503), "cold: {}", cold.body);
    assert_eq!(cold.header("retry-after"), Some("10"), "cold retry-after");
    let limited = get(addr, &format!("/?q={RATE_LIMITED_QUERY}")).await;
    assert_eq!(limited.status, Some(429), "rate-limited: {}", limited.body);
    assert_eq!(
        limited.header("retry-after"),
        Some("10"),
        "limited retry-after"
    );
    let failed = get(addr, &format!("/?q={ERROR_QUERY}")).await;
    assert_eq!(failed.status, Some(502), "failed: {}", failed.body);
    let hits = get(addr, "/?q=mindfulness").await;
    assert_eq!(hits.status, Some(200), "hits: {}", hits.body);
    assert!(
        hits.body.contains("MN 10"),
        "a hit is on the page: {}",
        hits.body
    );
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn no_store_goes_with_a_search_and_only_with_one() {
    let _one = exclusive();
    let addr = mock_server().await;
    let search = get(addr, "/?q=mindfulness").await;
    assert_eq!(search.header("cache-control"), Some("no-store"), "a search");
    for path in ["/", "/?q="] {
        let page = get(addr, path).await;
        assert_eq!(page.status, Some(200), "{path}");
        assert_eq!(page.header("cache-control"), None, "{path} is no search");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn an_unknown_path_is_a_404() {
    let _one = exclusive();
    let addr = mock_server().await;
    let page = get(addr, "/no/such/page").await;
    assert_eq!(page.status, Some(404), "{}", page.body);
    let head = head_of(&page.body);
    assert!(
        head.contains("<title>Anattā · PaliCanon Search</title>"),
        "{head}"
    );
    assert_eq!(head.matches(ROBOTS_NOINDEX).count(), 1, "{head}");
    assert!(!page.body.contains(r#"rel="canonical""#), "{head}");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_token_reaches_the_api_and_no_byte_of_the_hits_page() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let addr = serve(real(&api)).await;
    let page = get(addr, "/?q=metta").await;
    assert_eq!(page.status, Some(200), "{}", page.body);
    assert!(
        page.body.contains("the four establishments"),
        "the API's hit is on the page: {}",
        page.body
    );
    assert_eq!(api.calls(), 1, "one search, one call");
    assert_eq!(
        api.call(0).authorization,
        Some(format!("Bearer {CANARY}")),
        "the API got the token"
    );
    assert!(
        page.body.contains("__RESOLVED_RESOURCES"),
        "the page carries its hydration payload: {}",
        page.body
    );
    assert!(
        !page.everything().contains(CANARY),
        "token leaked: {}",
        page.body
    );
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_token_is_in_no_byte_of_the_error_page() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::error(401, "bad_token", "the token is wrong")]).await;
    let addr = serve(real(&api)).await;
    let page = get(addr, "/?q=metta").await;
    assert_eq!(page.status, Some(502), "{}", page.body);
    assert_eq!(api.calls(), 1, "the API was asked");
    assert!(
        !page.everything().contains(CANARY),
        "token leaked: {}",
        page.body
    );
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_server_fn_body_never_holds_the_token() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits(), Reply::error(401, "bad", "no")]).await;
    let addr = serve(real(&api)).await;
    for (call, want) in [(0, "the four establishments"), (1, "Failed")] {
        let answer = post_form(addr, "/api/search_passages", &form("metta")).await;
        assert_eq!(answer.status, Some(200), "call {call}: {}", answer.body);
        assert!(answer.body.contains(want), "call {call}: {}", answer.body);
        assert!(!answer.everything().contains(CANARY), "call {call} leaked");
    }
    assert_eq!(api.calls(), 2);
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_server_fn_route_answers_the_outcome_the_page_renders() {
    let _one = exclusive();
    let addr = mock_server().await;
    let rows = [
        (COLD_QUERY, 503, "Cold"),
        (RATE_LIMITED_QUERY, 429, "RateLimited"),
        (ERROR_QUERY, 502, "Failed"),
        ("mindfulness", 200, "mn10"),
    ];
    for (q, page_status, outcome) in rows {
        let page = get(addr, &format!("/?q={q}")).await;
        assert_eq!(page.status, Some(page_status), "page for {q}");
        let answer = post_form(addr, "/api/search_passages", &form(q)).await;
        assert_eq!(
            answer.status,
            Some(200),
            "server fn for {q}: {}",
            answer.body
        );
        assert!(
            answer.body.contains(outcome),
            "server fn for {q}: {}",
            answer.body
        );
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn an_oversized_post_is_rejected_before_it_reaches_the_api() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let addr = serve(real(&api)).await;
    let huge = form(&"a".repeat(64 * 1024));
    let answer = post_form(addr, "/api/search_passages", &huge).await;
    assert_eq!(answer.status, Some(500), "rejected: {}", answer.body);
    assert_eq!(api.calls(), 0, "the API never saw it");
}

/// T4: a body that is no form at all (whatever its `Content-Type`) is
/// refused with a 500 (leptos' `Args` error) before the handler runs: zero
/// calls to the API, and the refusal's text holds no token.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_body_that_is_not_a_form_is_refused_and_asks_the_api_nothing() {
    let _one = exclusive();
    let cases = [
        ("text/plain", "not a form"),
        ("text/plain", ""),
        ("application/json", r#"{"q":"metta"}"#),
    ];
    for (content_type, body) in cases {
        let api = MockApi::start(vec![Reply::hits()]).await;
        let addr = serve(real(&api)).await;
        let answer = post_typed(addr, "/api/search_passages", content_type, body).await;
        let case = format!("{content_type} {body:?}");
        assert_eq!(answer.status, Some(500), "{case}: {}", answer.body);
        assert_eq!(api.calls(), 0, "{case}: the API never saw it");
        assert!(!answer.everything().contains(CANARY), "{case}: leaked");
    }
}

/// Δ1 (review 005, round 2): a well-typed form that misses an argument
/// (`lang`, `mode` or `collection`) is refused like any unreadable body: a
/// 500, zero calls to the API.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_partial_form_is_refused() {
    let _one = exclusive();
    let forms = [
        "q=metta",
        "q=metta&lang=en",
        "q=metta&lang=en&mode=both",
        "lang=en&mode=both&collection=all",
    ];
    for body in forms {
        let api = MockApi::start(vec![Reply::hits()]).await;
        let addr = serve(real(&api)).await;
        let answer = post_typed(
            addr,
            "/api/search_passages",
            "application/x-www-form-urlencoded",
            body,
        )
        .await;
        assert_eq!(answer.status, Some(500), "{body}: {}", answer.body);
        assert_eq!(api.calls(), 0, "{body}: the API never saw it");
        assert!(!answer.everything().contains(CANARY), "{body}: leaked");
    }
}

/// T4, pinned: the wrong `Content-Type` alone is no refusal: the body is
/// read as the form (leptos 0.8), the answer is the outcome like any other.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_valid_form_under_text_plain_is_answered_like_any_other() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let addr = serve(real(&api)).await;
    let answer = post_typed(addr, "/api/search_passages", "text/plain", &form("metta")).await;
    assert_eq!(answer.status, Some(200), "{}", answer.body);
    assert_eq!(api.calls(), 1);
    assert!(!answer.everything().contains(CANARY), "leaked");
}

/// T6 (review 005, round 3): an empty search box is a valid no-op: the
/// server returns 200, never asks the API, and does not set `Retry-After`
/// or `Cache-Control: no-store` (the home may be cached).
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn an_empty_search_box_is_a_valid_no_op() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let addr = serve(real(&api)).await;
    let answer = post_form(
        addr,
        "/api/search_passages",
        "q=&lang=en&mode=both&collection=all",
    )
    .await;
    assert_eq!(answer.status, Some(200), "{}", answer.body);
    assert_eq!(api.calls(), 0, "the API was never called");
    assert_eq!(
        answer.header("retry-after"),
        None,
        "no retry-after for blank query"
    );
    assert_eq!(
        answer.header("cache-control"),
        None,
        "the home may be cached"
    );
    assert!(!answer.everything().contains(CANARY), "leaked");
}

/// The origin secret of the guard tests: no real one looks like it.
const SECRET: &str = "origin_canary_router_2e8c";

/// The mock source behind a guard that wants [`SECRET`].
async fn guarded_mock() -> SocketAddr {
    let origin = Origin::Checked(OriginSecret::new(SECRET));
    serve_with(Source::Mock(MockSource), origin).await
}

/// A refusal says nothing: a 403, an empty body, no echo, nothing cached.
fn assert_refused(answer: &Http, case: &str) {
    assert_eq!(answer.status, Some(403), "{case}: {}", answer.body);
    assert_eq!(answer.body, "", "{case}: the body is empty");
    assert_eq!(answer.header(ORIGIN_HEADER), None, "{case}: no echo");
    assert_eq!(answer.header("cache-control"), Some("no-store"), "{case}");
    assert!(!answer.everything().contains(SECRET), "{case}: leaked");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_request_without_the_origin_header_is_a_403() {
    let _one = exclusive();
    let addr = guarded_mock().await;
    assert_refused(&get(addr, "/").await, "no header");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_wrong_empty_or_partial_secret_is_a_403() {
    let _one = exclusive();
    let addr = guarded_mock().await;
    let prefix = &SECRET[..SECRET.len() - 1];
    let longer = format!("{SECRET}x");
    let upper = SECRET.to_ascii_uppercase();
    let values = [
        ("wrong", "not_the_secret_at_all_"),
        ("empty", ""),
        ("a prefix", prefix),
        ("longer", longer.as_str()),
        ("other case", upper.as_str()),
    ];
    for (case, value) in values {
        let answer = get_with(addr, "/", &[(ORIGIN_HEADER, value)]).await;
        assert_refused(&answer, case);
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn two_origin_headers_are_a_403_even_when_one_is_right() {
    let _one = exclusive();
    let addr = guarded_mock().await;
    for pair in [
        [(ORIGIN_HEADER, SECRET), (ORIGIN_HEADER, "other")],
        [(ORIGIN_HEADER, "other"), (ORIGIN_HEADER, SECRET)],
        [(ORIGIN_HEADER, SECRET), (ORIGIN_HEADER, SECRET)],
    ] {
        assert_refused(&get_with(addr, "/", &pair).await, "two headers");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_right_secret_gets_the_page_and_the_server_function() {
    let _one = exclusive();
    let addr = guarded_mock().await;
    let header = [(ORIGIN_HEADER, SECRET)];
    let page = get_with(addr, "/?q=mindfulness", &header).await;
    assert_eq!(page.status, Some(200), "{}", page.body);
    assert!(page.body.contains("MN 10"), "{}", page.body);
    let answer = post_form_with(addr, "/api/search_passages", &form("mindfulness"), &header).await;
    assert_eq!(answer.status, Some(200), "{}", answer.body);
    assert!(answer.body.contains("mn10"), "{}", answer.body);
    let missing = get_with(addr, "/no/such/page", &header).await;
    assert_eq!(missing.status, Some(404), "the guard lets the 404 through");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_search_without_the_header_asks_the_api_nothing() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let origin = Origin::Checked(OriginSecret::new(SECRET));
    let addr = serve_with(real(&api), origin).await;
    let answer = post_form_with(addr, "/api/search_passages", &form("metta"), &[]).await;
    assert_refused(&answer, "server function");
    let page = get(addr, "/?q=metta").await;
    assert_refused(&page, "search page");
    assert_eq!(api.calls(), 0, "zero calls to the API");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_static_files_and_unknown_paths_are_refused_too() {
    let _one = exclusive();
    let addr = guarded_mock().await;
    for path in [
        "/pkg/search-front.js",
        "/pkg/search-front.wasm",
        "/favicon.ico",
        "/no/such/page",
        "/api/search_passages",
        "/api/unknown",
    ] {
        assert_refused(&get(addr, path).await, path);
    }
}

/// Pair: guard x body limit. Without the header an oversized body is a 403,
/// with it the limit answers as before (a 500, zero calls to the API).
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_guard_comes_before_the_body_limit() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits()]).await;
    let origin = Origin::Checked(OriginSecret::new(SECRET));
    let addr = serve_with(real(&api), origin).await;
    let huge = form(&"a".repeat(64 * 1024));
    let refused = post_form_with(addr, "/api/search_passages", &huge, &[]).await;
    assert_eq!(refused.status, Some(403), "{}", refused.body);
    let header = [(ORIGIN_HEADER, SECRET)];
    let limited = post_form_with(addr, "/api/search_passages", &huge, &header).await;
    assert_eq!(limited.status, Some(500), "{}", limited.body);
    assert_eq!(api.calls(), 0, "the API never saw either");
}

/// Pair: guard x token. A page served to the right header holds neither the
/// API token nor the origin secret.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_page_holds_neither_the_api_token_nor_the_origin_secret() {
    let _one = exclusive();
    let api = MockApi::start(vec![Reply::hits(), Reply::hits()]).await;
    let origin = Origin::Checked(OriginSecret::new(SECRET));
    let addr = serve_with(real(&api), origin).await;
    let header = [(ORIGIN_HEADER, SECRET)];
    let page = get_with(addr, "/?q=metta", &header).await;
    assert_eq!(page.status, Some(200), "{}", page.body);
    let answer = post_form_with(addr, "/api/search_passages", &form("metta"), &header).await;
    assert_eq!(answer.status, Some(200), "{}", answer.body);
    for (what, text) in [("page", page.everything()), ("fn", answer.everything())] {
        assert!(!text.contains(CANARY), "{what}: API token leaked");
        assert!(!text.contains(SECRET), "{what}: origin secret leaked");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn an_open_origin_checks_nothing() {
    let _one = exclusive();
    let addr = mock_server().await;
    let page = get(addr, "/").await;
    assert_eq!(page.status, Some(200), "{}", page.body);
}

/// `method path` carrying `headers` (name, value).
async fn call(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)]) -> Http {
    let extra = header_lines(headers);
    let request = format!("{method} {path} HTTP/1.0\r\nHost: localhost\r\n{extra}\r\n");
    send(addr, request.into_bytes()).await
}

/// The probe: a plain `ok`, never cached, never rendered, GET and HEAD.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn healthz_answers_ok_as_plain_text_and_is_never_cached() {
    let _one = exclusive();
    let addr = mock_server().await;
    for method in ["GET", "HEAD"] {
        let probe = call(addr, method, "/healthz", &[]).await;
        assert_eq!(probe.status, Some(200), "{method}: {}", probe.body);
        assert_eq!(probe.header("content-type"), Some("text/plain"), "{method}");
        assert_eq!(probe.header("cache-control"), Some("no-store"), "{method}");
        let body = if method == "GET" { "ok" } else { "" };
        assert_eq!(probe.body, body, "{method}");
    }
}

/// `/healthz` is behind the guard like every route: refused without the
/// secret, `ok` with it, and with an open origin it needs nothing.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn healthz_is_behind_the_origin_guard() {
    let _one = exclusive();
    let open = mock_server().await;
    assert_eq!(get(open, "/healthz").await.body, "ok", "open origin");
    let guarded = guarded_mock().await;
    assert_refused(&get(guarded, "/healthz").await, "healthz without header");
    let probe = get_with(guarded, "/healthz", &[(ORIGIN_HEADER, SECRET)]).await;
    assert_eq!((probe.status, probe.body.as_str()), (Some(200), "ok"));
}

/// A probe every few seconds is no traffic: no log line for `/healthz`,
/// while a real request (the control, here a moved page) logs its one line.
#[tokio::test(flavor = "current_thread")]
async fn healthz_is_not_logged_but_a_moved_page_is() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::prelude::*;

    let options = LeptosOptions::builder().output_name("search-front").build();
    let app = router(options, Arc::new(Source::Mock(MockSource)), Origin::Open);
    let output = crate::telemetry::tests::Capture::default();
    let subscriber = || {
        let writer = output.clone();
        tracing_subscriber::registry().with(crate::telemetry::server::layer(move || writer.clone()))
    };
    let mut seen = Vec::new();
    for path in ["/healthz", "/privacy"] {
        let request = Request::get(path).body(Body::empty()).expect("a request");
        let status = app
            .clone()
            .oneshot(request)
            .with_subscriber(subscriber())
            .await
            .expect("an answer")
            .status();
        seen.push((path, status.as_u16(), output.text()));
    }
    assert_eq!(seen[0].1, 200, "{seen:?}");
    assert_eq!(seen[0].2, "", "healthz logged: {seen:?}");
    assert_eq!(seen[1].1, 301, "{seen:?}");
    assert!(
        seen[1].2.contains(r#""http.route":"/privacy""#),
        "the control logs one line: {seen:?}"
    );
}

/// The four moved pages.
const MOVED: [&str; 4] = ["acknowledgements", "terms", "privacy", "support"];

/// A request that picks `lang` (en, fr, vi) by cookie, by `Accept-Language`
/// or by nothing, as `(label, headers)`.
fn language_requests(lang: &str) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    match lang {
        "en" => vec![
            ("no header", vec![]),
            (
                "accept en",
                vec![("Accept-Language", "en-GB,en;q=0.9".into())],
            ),
            (
                "accept de",
                vec![("Accept-Language", "de-DE,de;q=0.9".into())],
            ),
            ("cookie en", vec![("Cookie", "pc_lang=en".into())]),
        ],
        code => vec![
            (
                "cookie",
                vec![("Cookie", format!("a=b; pc_lang={code}; c=d"))],
            ),
            (
                "accept-language",
                vec![(
                    "Accept-Language",
                    format!("{code}-XX,{code};q=0.9,en;q=0.5"),
                )],
            ),
        ],
    }
}

/// 4 pages x 3 languages x slash / no slash x GET / HEAD: a 301 to the
/// page on palicanon.app (en bare, fr and vi under their prefix), with the
/// slash form as target, no body, and a verdict that depends on the
/// request's language, so it is never cached for good.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_moved_pages_are_a_301_to_palicanon_app_in_the_language() {
    let _one = exclusive();
    let addr = mock_server().await;
    for (lang, prefix) in [("en", ""), ("fr", "/fr"), ("vi", "/vi")] {
        for (how, headers) in language_requests(lang) {
            let headers: Vec<(&str, &str)> =
                headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
            for page in MOVED {
                for path in [format!("/{page}"), format!("/{page}/")] {
                    for method in ["GET", "HEAD"] {
                        let case = format!("{method} {path} {lang} ({how})");
                        let answer = call(addr, method, &path, &headers).await;
                        let want = format!("https://palicanon.app{prefix}/{page}/");
                        assert_eq!(answer.status, Some(301), "{case}");
                        assert_eq!(answer.header("location"), Some(want.as_str()), "{case}");
                        assert_eq!(answer.header("cache-control"), Some("no-cache"), "{case}");
                        assert_eq!(
                            answer.header("vary"),
                            Some("Cookie, Accept-Language"),
                            "{case}"
                        );
                        assert_eq!(answer.body, "", "{case}: no body");
                    }
                }
            }
        }
    }
}

/// The cookie decides over `Accept-Language`, as on every page of the site;
/// the query string is not carried to palicanon.app.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_cookie_wins_over_accept_language_and_the_query_is_dropped() {
    let _one = exclusive();
    let addr = mock_server().await;
    let both = [("Cookie", "pc_lang=vi"), ("Accept-Language", "fr")];
    let answer = call(addr, "GET", "/terms", &both).await;
    assert_eq!(
        answer.header("location"),
        Some("https://palicanon.app/vi/terms/")
    );
    let answer = call(addr, "GET", "/support/?q=metta&utm_source=x", &[]).await;
    assert_eq!(answer.status, Some(301), "{}", answer.body);
    assert_eq!(
        answer.header("location"),
        Some("https://palicanon.app/support/")
    );
}

/// Only the four paths move: a longer path, a near miss or a page that
/// never existed here is the Leptos fallback's 404, no redirect.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn other_paths_are_not_moved() {
    let _one = exclusive();
    let addr = mock_server().await;
    for path in [
        "/privacyx",
        "/xprivacy",
        "/privacy/x",
        "/legal",
        "/terms//",
        "/Privacy",
    ] {
        let answer = get(addr, path).await;
        assert_eq!(answer.status, Some(404), "{path}");
        assert_eq!(answer.header("location"), None, "{path}");
    }
}

/// The rule of `bot`'s group in a robots.txt: the first line after its
/// `User-agent` line that names no other agent.
fn robots_rule_for<'a>(robots: &'a str, bot: &str) -> Option<&'a str> {
    let agent = format!("User-agent: {bot}");
    let mut lines = robots.lines().skip_while(|line| *line != agent);
    lines.next()?;
    lines.find(|line| !line.starts_with("User-agent: "))
}

/// `/robots.txt`: www's rule (search and answer bots allowed, training
/// bots refused), the sitemap named last, GET and HEAD, asked not to be
/// indexed itself (`X-Robots-Tag`).
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn robots_txt_is_www_s_rule_and_names_the_sitemap() {
    let _one = exclusive();
    let addr = mock_server().await;
    for method in ["GET", "HEAD"] {
        let answer = call(addr, method, "/robots.txt", &[]).await;
        assert_eq!(answer.status, Some(200), "{method}: {}", answer.body);
        assert_eq!(
            answer.header("content-type"),
            Some("text/plain; charset=utf-8"),
            "{method}"
        );
        assert_eq!(answer.header("x-robots-tag"), Some("noindex"), "{method}");
        if method == "GET" {
            let body = answer.body.as_str();
            assert_eq!(body, crate::seo::robots::robots_txt());
            for (bot, rule) in [
                ("Googlebot", "Allow: /"),
                ("GPTBot", "Disallow: /"),
                ("Applebot", "Allow: /"),
                ("Applebot-Extended", "Disallow: /"),
            ] {
                assert_eq!(robots_rule_for(body, bot), Some(rule), "{bot}: {body}");
            }
            assert_eq!(
                body.lines().rfind(|line| !line.is_empty()),
                Some("Sitemap: https://search.palicanon.app/sitemap.xml"),
                "{body}"
            );
        } else {
            assert_eq!(answer.body, "", "HEAD: no body");
        }
    }
}

/// `/sitemap.xml`: XML, not indexed itself, and only the home page: the
/// one stable page of the site. The language is negotiated (cookie, then
/// `Accept-Language`) on that one URL, so its only alternate is
/// `x-default`; no search with a query, no moved legal page.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_sitemap_lists_the_home_page_only() {
    let _one = exclusive();
    let addr = mock_server().await;
    for method in ["GET", "HEAD"] {
        let answer = call(addr, method, "/sitemap.xml", &[]).await;
        assert_eq!(answer.status, Some(200), "{method}: {}", answer.body);
        assert_eq!(
            answer.header("content-type"),
            Some("application/xml"),
            "{method}"
        );
        assert_eq!(answer.header("x-robots-tag"), Some("noindex"), "{method}");
    }
    let body = get(addr, "/sitemap.xml").await.body;
    assert!(
        body.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#),
        "{body}"
    );
    assert!(
        body.contains(r#"xmlns="http://www.sitemaps.org/schemas/sitemap/0.9""#),
        "{body}"
    );
    assert!(
        body.contains(r#"xmlns:xhtml="http://www.w3.org/1999/xhtml""#),
        "{body}"
    );
    let locs: Vec<&str> = body
        .split("<loc>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</loc>").map(|(loc, _)| loc))
        .collect();
    assert_eq!(locs, ["https://search.palicanon.app/"], "{body}");
    assert!(
        body.contains(
            r#"<xhtml:link rel="alternate" hreflang="x-default" href="https://search.palicanon.app/"/>"#
        ),
        "{body}"
    );
    let hrefs = body
        .split("href=\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(href, _)| href));
    for url in locs.iter().copied().chain(hrefs) {
        assert!(!url.contains(['?', '&']), "a query in {url}");
    }
    for page in MOVED {
        assert!(!body.contains(page), "{page} in {body}");
    }
}

/// Both files are behind the origin guard like every route.
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn robots_and_sitemap_are_behind_the_origin_guard() {
    let _one = exclusive();
    let guarded = guarded_mock().await;
    for path in ["/robots.txt", "/sitemap.xml"] {
        assert_refused(&get(guarded, path).await, path);
        let answer = get_with(guarded, path, &[(ORIGIN_HEADER, SECRET)]).await;
        assert_eq!(answer.status, Some(200), "{path}");
    }
}

// The head of every page (task 039).

/// The home's title, the same English sentence in every language.
const HOME_TITLE: &str = "PaliCanon Search: search the Pāli Canon by words or by meaning";

/// The robots meta of a page that asks not to be indexed.
const ROBOTS_NOINDEX: &str = r#"<meta name="robots" content="noindex">"#;

/// The share card's seven tags, the same on every page.
const SHARE_CARD: [&str; 7] = [
    r#"<meta property="og:type" content="website">"#,
    r#"<meta property="og:site_name" content="PaliCanon Search">"#,
    r#"<meta property="og:image" content="https://search.palicanon.app/og.png">"#,
    r#"<meta property="og:image:width" content="1200">"#,
    r#"<meta property="og:image:height" content="630">"#,
    r#"<meta property="og:image:alt" content="Search the Pāli Canon by words or by meaning.">"#,
    r#"<meta name="twitter:card" content="summary_large_image">"#,
];

/// The document's `<head>`, from `<head>` to `</head>` (empty without one).
fn head_of(body: &str) -> &str {
    let start = body.find("<head>").unwrap_or(body.len());
    let rest = body.get(start..).unwrap_or_default();
    rest.get(..rest.find("</head>").unwrap_or(rest.len()))
        .unwrap_or_default()
}

/// The locale's `seo_description` in `lang` (en, fr, vi).
fn seo_description(lang: &str) -> String {
    let json = match lang {
        "fr" => include_str!("../../locales/fr.json"),
        "vi" => include_str!("../../locales/vi.json"),
        _ => include_str!("../../locales/en.json"),
    };
    let strings: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    strings["seo_description"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The `content` of the head's meta opened by `opening` (`name="..."` or
/// `property="..."`), its entities decoded; `None` without that meta.
fn meta_content(head: &str, opening: &str) -> Option<String> {
    let open = format!(r#"<meta {opening} content=""#);
    let rest = head.split_once(open.as_str())?.1;
    let raw = rest.split_once('"')?.0;
    Some(
        raw.replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&quot;", "\"")
            .replace("&amp;", "&"),
    )
}

/// The head's `<title>`, `<meta>` and `<link>` tags, in order, but the
/// bundle's two links (their `crossorigin` nonce changes on each request).
fn head_tags(head: &str) -> Vec<&str> {
    head.split('<')
        .filter(|tag| {
            ["title>", "meta ", "link "]
                .iter()
                .any(|t| tag.starts_with(t))
        })
        .filter(|tag| !tag.contains("crossorigin="))
        .collect()
}

/// The home's head, `case` naming the request: its title, the English
/// description, the canonical `/`, the `og:*` mirrors, no robots meta.
fn assert_the_home_head(page: &Http, case: &str) {
    assert_eq!(page.status, Some(200), "{case}: {}", page.body);
    let head = head_of(&page.body);
    let description = seo_description("en");
    assert!(
        head.contains(&format!("<title>{HOME_TITLE}</title>")),
        "{case}: {head}"
    );
    assert_eq!(
        meta_content(head, r#"name="description""#),
        Some(description.clone()),
        "{case}"
    );
    // leptos_meta's `Link` writes `href` before `rel`.
    let canonical = r#"<link href="https://search.palicanon.app/" rel="canonical">"#;
    assert_eq!(head.matches(canonical).count(), 1, "{case}: {head}");
    assert_eq!(
        meta_content(head, r#"property="og:title""#).as_deref(),
        Some(HOME_TITLE),
        "{case}"
    );
    assert_eq!(
        meta_content(head, r#"property="og:description""#),
        Some(description),
        "{case}"
    );
    let url = meta_content(head, r#"property="og:url""#);
    assert_eq!(
        url.as_deref(),
        Some("https://search.palicanon.app/"),
        "{case}"
    );
    assert!(!page.body.contains(r#"name="robots""#), "{case}: {head}");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_home_head_has_its_title_description_canonical_and_og() {
    let _one = exclusive();
    let addr = mock_server().await;
    assert_the_home_head(&get(addr, "/").await, "/");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_url_without_a_query_is_the_home_whatever_else_it_holds() {
    let _one = exclusive();
    let addr = mock_server().await;
    for path in ["/?passage=2", "/?c=mn&mode=words", "/?q=%20"] {
        assert_the_home_head(&get(addr, path).await, path);
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_page_of_results_is_not_indexed_and_has_no_canonical() {
    let _one = exclusive();
    let addr = mock_server().await;
    let description = seo_description("en");
    for path in ["/?q=metta", "/?q=metta&c=mn"] {
        let page = get(addr, path).await;
        assert_eq!(page.status, Some(200), "{path}: {}", page.body);
        let head = head_of(&page.body);
        assert!(
            head.contains(&format!("<title>{HOME_TITLE}</title>")),
            "{path}: {head}"
        );
        assert_eq!(
            meta_content(head, r#"name="description""#),
            Some(description.clone()),
            "{path}"
        );
        assert_eq!(
            meta_content(head, r#"property="og:title""#).as_deref(),
            Some(HOME_TITLE),
            "{path}"
        );
        let og_description = meta_content(head, r#"property="og:description""#);
        assert_eq!(og_description, Some(description.clone()), "{path}");
        assert_eq!(head.matches(ROBOTS_NOINDEX).count(), 1, "{path}: {head}");
        assert!(!page.body.contains(r#"rel="canonical""#), "{path}: {head}");
        assert!(!page.body.contains(r#""og:url""#), "{path}: {head}");
        assert!(!page.body.contains("application/ld+json"), "{path}: {head}");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_head_of_a_page_of_results_does_not_depend_on_the_query() {
    let _one = exclusive();
    let addr = mock_server().await;
    let plain = get(addr, "/?q=metta").await;
    let hostile = get(
        addr,
        "/?q=%3C%2Ftitle%3E%3Cscript%3Ealert(1)%3C%2Fscript%3E",
    )
    .await;
    assert_eq!(hostile.status, Some(200), "{}", hostile.body);
    let (plain, hostile) = (head_of(&plain.body), head_of(&hostile.body));
    assert!(!head_tags(plain).is_empty(), "{plain}");
    assert_eq!(head_tags(plain), head_tags(hostile));
    assert!(!hostile.contains("alert(1)"), "{hostile}");
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn every_page_carries_the_share_card() {
    let _one = exclusive();
    let addr = mock_server().await;
    for path in ["/", "/?q=metta", "/nope"] {
        let page = get(addr, path).await;
        let head = head_of(&page.body);
        for tag in SHARE_CARD {
            assert_eq!(head.matches(tag).count(), 1, "{path}: {tag}: {head}");
        }
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_home_has_the_website_json_ld() {
    let _one = exclusive();
    let addr = mock_server().await;
    let page = get(addr, "/").await;
    let open = r#"type="application/ld+json""#;
    assert_eq!(page.body.matches(open).count(), 1, "{}", page.body);
    let head = head_of(&page.body);
    let text = head.split_once(open).map_or("", |(_, rest)| rest);
    let text = text.split_once('>').map_or("", |(_, rest)| rest);
    let text = text.split_once("</script>").map_or("", |(text, _)| text);
    assert!(!text.contains('<'), "{text}");
    let graph: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let nodes = graph["@graph"].as_array().cloned().unwrap_or_default();
    assert!(
        nodes.iter().any(|node| node["@type"] == "WebSite"),
        "{text}"
    );
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_home_title_is_english_in_every_language() {
    let _one = exclusive();
    let addr = mock_server().await;
    for lang in ["fr", "vi"] {
        let cookie = format!("pc_lang={lang}");
        let page = get_with(addr, "/", &[("Cookie", cookie.as_str())]).await;
        assert!(page.body.contains(&format!(r#"lang="{lang}""#)), "{lang}");
        let head = head_of(&page.body);
        assert!(
            head.contains(&format!("<title>{HOME_TITLE}</title>")),
            "{lang}: {head}"
        );
        let og_title = meta_content(head, r#"property="og:title""#);
        assert_eq!(og_title.as_deref(), Some(HOME_TITLE), "{lang}");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn the_description_follows_the_language() {
    let _one = exclusive();
    let addr = mock_server().await;
    for lang in ["en", "fr", "vi"] {
        let cookie = format!("pc_lang={lang}");
        let page = get_with(addr, "/", &[("Cookie", cookie.as_str())]).await;
        let head = head_of(&page.body);
        let description = Some(seo_description(lang));
        assert_eq!(
            meta_content(head, r#"name="description""#),
            description,
            "{lang}"
        );
        let og_description = meta_content(head, r#"property="og:description""#);
        assert_eq!(og_description, description, "{lang}");
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn each_document_has_one_title() {
    let _one = exclusive();
    let addr = mock_server().await;
    for path in ["/", "/?q=metta", "/nope"] {
        let page = get(addr, path).await;
        assert_eq!(
            page.body.matches("<title").count(),
            1,
            "{path}: {}",
            page.body
        );
    }
}

#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn og_png_is_served() {
    let _one = exclusive();
    let addr = mock_server().await;
    let image = get(addr, "/og.png").await;
    assert_eq!(image.status, Some(200), "{}", image.body);
    assert_eq!(image.header("content-type"), Some("image/png"));
}
