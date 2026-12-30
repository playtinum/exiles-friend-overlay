//! Requests to the official Trade Site for the Price Check (spec 0004,
//! "Network" and "The search"; ADR 0004). After LazyPoe2's `trade.rs`
//! (GPL-3.0, ADR 0005), without its login and travel parts.
//!
//! - Only `https://www.pathofexile.com/api/trade2/…`, at the addresses the
//!   Trade Site's own pages use, and only on a command from the Price Check
//!   or Settings window (a key press or a click of the user).
//! - No login, ever: no cookie is set or kept, redirects are not followed.
//! - Within the limits the site sends back ([`crate::core::rate_limit`]): a
//!   request that would break one is not sent and the caller gets
//!   `wait:<seconds>`. Nothing is queued or retried.
//! - The browser is opened only at the Trade Site's search address, built here.

use crate::core::rate_limit::Limiter;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Who to contact about this tool, for the User-Agent GGG asks for
/// (https://www.pathofexile.com/developer/docs, "User Agent"): the URL of the
/// project's public repository. A build in which it is empty sends **no
/// request** to the Trade Site (spec 0004, "Decisions", 1).
const CONTACT: &str = "https://github.com/playtinum/exiles-friend-overlay";

const NOT_SET_UP: &str = "Trade site requests are not set up in this build.";
const NO_ANSWER: &str = "The trade site did not answer.";
const HOST: &str = "https://www.pathofexile.com";
/// Listings fetched in one request (the site's maximum).
const FETCH_MAX: usize = 10;
const LISTING_ID_MAX: usize = 128;
const SEARCH_ID_MAX: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The kinds of request, each with its own limits on the Trade Site.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Search,
    Fetch,
    Leagues,
}

struct Limits {
    search: Limiter,
    fetch: Limiter,
    leagues: Limiter,
}

static LIMITS: Mutex<Option<Limits>> = Mutex::new(None);

fn with_limiter<T>(kind: Kind, f: impl FnOnce(&mut Limiter) -> T) -> T {
    let mut limits = LIMITS.lock().unwrap_or_else(|e| e.into_inner());
    // Until the site tells its own: about what it allows today, on the safe side.
    let limits = limits.get_or_insert_with(|| Limits {
        search: Limiter::new(&[(5, 10), (15, 60), (30, 300)]),
        fetch: Limiter::new(&[(12, 4), (16, 12)]),
        leagues: Limiter::new(&[(3, 10)]),
    });
    f(match kind {
        Kind::Search => &mut limits.search,
        Kind::Fetch => &mut limits.fetch,
        Kind::Leagues => &mut limits.leagues,
    })
}

/// Where requests go and who sends them; tests point it at a local server.
struct Site {
    host: String,
    contact: &'static str,
    https_only: bool,
}

impl Site {
    fn official() -> Site {
        Site { host: HOST.into(), contact: CONTACT, https_only: true }
    }

    /// `ExilesFriend/<version> (contact: <url>)`. GGG's format starts with
    /// `OAuth {clientId}/`; Exiles Friend has no client id (GGG takes no new
    /// applications at the moment) and does not make one up.
    fn user_agent(&self) -> Option<String> {
        let contact = self.contact.trim();
        (!contact.is_empty()).then(|| format!("ExilesFriend/{} (contact: {contact})", env!("CARGO_PKG_VERSION")))
    }

    fn client(&self) -> Result<reqwest::Client, String> {
        let user_agent = self.user_agent().ok_or(NOT_SET_UP)?;
        reqwest::Client::builder()
            .user_agent(user_agent)
            .timeout(TIMEOUT)
            .https_only(self.https_only)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())
    }

    /// Sends one request within the limits, or says how long to wait.
    async fn send(&self, kind: Kind, request: reqwest::RequestBuilder) -> Result<Value, String> {
        if let Some(secs) = with_limiter(kind, |l| l.wait(Instant::now())) {
            return Err(format!("wait:{secs}"));
        }
        let started = Instant::now();
        with_limiter(kind, |l| l.sent(started));
        let response = request.send().await.map_err(|e| {
            logln!("trade {kind:?}: no answer after {} ms: {e}", started.elapsed().as_millis());
            NO_ANSWER.to_string()
        })?;
        let now = Instant::now();
        let headers = response.headers().clone();
        let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        with_limiter(kind, |l| l.learn(&header, now));
        let status = response.status();
        logln!(
            "trade {kind:?}: {} in {} ms, limits {} used {}",
            status.as_u16(),
            started.elapsed().as_millis(),
            header("x-rate-limit-ip").unwrap_or_default(),
            header("x-rate-limit-ip-state").unwrap_or_default()
        );
        if status.as_u16() == 429 {
            let secs = header("retry-after").and_then(|v| v.trim().parse().ok()).unwrap_or(60);
            with_limiter(kind, |l| l.block(now, secs));
            return Err(format!("wait:{secs}"));
        }
        let body = response.bytes().await.map_err(|_| NO_ANSWER.to_string())?;
        read(status.as_u16(), &body)
    }

    async fn search(&self, league: &str, query: &Value) -> Result<Value, String> {
        check_league(league)?;
        let url = format!("{}/api/trade2/search/poe2/{}", self.host, urlencode(league));
        let request = self.client()?.post(url).header("Content-Type", "application/json").body(query.to_string());
        self.send(Kind::Search, request).await
    }

    async fn fetch(&self, search_id: &str, ids: &[String]) -> Result<Value, String> {
        check_ids(search_id, ids)?;
        let url = format!("{}/api/trade2/fetch/{}?query={search_id}", self.host, ids.join(","));
        Ok(self.send(Kind::Fetch, self.client()?.get(url)).await?["result"].take())
    }

    async fn leagues(&self) -> Result<Vec<League>, String> {
        let url = format!("{}/api/trade2/data/leagues", self.host);
        let json = self.send(Kind::Leagues, self.client()?.get(url)).await?;
        Ok(leagues_of(&json))
    }
}

/// The User-Agent of every request this tool sends, or none in a build without a contact.
pub(crate) fn user_agent() -> Option<String> {
    Site::official().user_agent()
}

/// A League as the Trade Site lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct League {
    pub id: String,
    pub text: String,
}

/// The PoE2 Leagues of the site's league list (`{ result: [{ id, realm, text }] }`).
fn leagues_of(json: &Value) -> Vec<League> {
    json["result"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["realm"].as_str().is_none_or(|realm| realm == "poe2"))
        .filter_map(|l| {
            let id = l["id"].as_str()?.to_string();
            let text = l["text"].as_str().unwrap_or(&id).to_string();
            check_league(&id).ok().map(|_| League { id, text })
        })
        .collect()
}

fn read(status: u16, body: &[u8]) -> Result<Value, String> {
    let json: Value = serde_json::from_slice(body).map_err(|_| format!("The trade site answered {status}."))?;
    if !(200..300).contains(&status) {
        let message: String = json["error"]["message"].as_str().unwrap_or("error").chars().take(200).collect();
        return Err(format!("The trade site answered {status}: {message}"));
    }
    Ok(json)
}

/// A League id is a name like `Standard` or `Rise of the Abyssal`: not
/// empty, and nothing that could be read as part of a path.
pub(crate) fn check_league(league: &str) -> Result<(), String> {
    if league.trim().is_empty() {
        return Err("No league chosen: pick one in Settings.".into());
    }
    let ok = league.len() <= 100 && !league.chars().any(|c| c.is_control() || c == '/' || c == '\\') && !league.contains("..");
    ok.then_some(()).ok_or_else(|| "bad league".to_string())
}

/// A search id and 1 to 10 listing ids, each only of `[A-Za-z0-9_-]`, so
/// that nothing else can end up in the request's address. A listing id is
/// 64 characters; a search id is short for a simple search and grows with
/// the search (it is the packed query: 136 characters seen for one filter).
fn check_ids(search_id: &str, ids: &[String]) -> Result<(), String> {
    let plain = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !plain(search_id, SEARCH_ID_MAX) {
        return Err(format!("The trade site's search id is not usable ({} characters).", search_id.len()));
    }
    let ok = !ids.is_empty() && ids.len() <= FETCH_MAX && ids.iter().all(|id| plain(id, LISTING_ID_MAX));
    ok.then_some(()).ok_or_else(|| format!("The trade site's listing ids are not usable ({} ids).", ids.len()))
}

pub(crate) fn urlencode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The address of a search on the Trade Site, for the browser. Whatever the
/// League and the query are, the result starts with the site's search
/// address: both are percent-encoded.
fn trade_site_url(league: &str, query: &Value) -> Result<String, String> {
    check_league(league)?;
    if !query.is_object() {
        return Err("bad search".into());
    }
    Ok(format!("{HOST}/trade2/search/poe2/{}?q={}", urlencode(league), urlencode(&query.to_string())))
}

/// Searches the Trade Site: `{ id, total, result: [listing ids, cheapest first] }`.
#[tauri::command]
pub async fn trade_search(league: String, query: Value) -> Result<Value, String> {
    logln!("trade search in {league:?}: {query}");
    let found = Site::official().search(&league, &query).await;
    match &found {
        Ok(json) => logln!(
            "trade search: {} found, {} ids, search id of {} characters",
            json["total"],
            json["result"].as_array().map_or(0, Vec::len),
            json["id"].as_str().map_or(0, str::len)
        ),
        Err(e) => logln!("trade search failed: {e}"),
    }
    found
}

/// The Listings (price, seller, Item) of up to 10 ids of a search.
#[tauri::command]
pub async fn trade_fetch(search_id: String, ids: Vec<String>) -> Result<Value, String> {
    let listings = Site::official().fetch(&search_id, &ids).await;
    match &listings {
        Ok(json) => logln!("trade fetch: asked for {}, got {}", ids.len(), json.as_array().map_or(0, Vec::len)),
        Err(e) => logln!("trade fetch failed ({} ids, search id of {} characters): {e}", ids.len(), search_id.len()),
    }
    listings
}

/// The Trade Site's PoE2 Leagues, for Settings.
#[tauri::command]
pub async fn trade_leagues() -> Result<Vec<League>, String> {
    let leagues = Site::official().leagues().await;
    match &leagues {
        Ok(list) => logln!("trade leagues: {}", list.iter().map(|l| l.id.as_str()).collect::<Vec<_>>().join(", ")),
        Err(e) => logln!("trade leagues failed: {e}"),
    }
    leagues
}

/// The Trade Site's exchange page for one Item (its exchange id), paid with
/// exalted orbs (an exalted orb: with divine orbs).
fn trade_exchange_url(league: &str, id: &str) -> Result<String, String> {
    check_league(league)?;
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("This is not an exchange item.".into());
    }
    let have = if id == "exalted" { "divine" } else { "exalted" };
    let query = serde_json::json!({ "exchange": { "status": { "option": "securable" }, "have": [have], "want": [id] } });
    Ok(format!("{HOST}/trade2/exchange/poe2/{}?q={}", urlencode(league), urlencode(&query.to_string())))
}

/// Opens the Trade Site's exchange for one Item in the default browser.
/// Sends nothing from the app itself.
#[tauri::command]
pub fn open_trade_exchange(league: String, id: String) -> Result<(), String> {
    let url = trade_exchange_url(&league, &id).inspect_err(|e| logln!("trade exchange link failed: {e}"))?;
    logln!("trade exchange opened in the browser for {league:?}: {id}");
    crate::platform::open_in_browser(&url).then_some(()).ok_or_else(|| "The browser could not be opened.".to_string())
}

/// Opens a search on the Trade Site in the default browser. Sends nothing
/// from the app itself.
#[tauri::command]
pub fn open_trade_site(league: String, query: Value) -> Result<(), String> {
    let url = trade_site_url(&league, &query).inspect_err(|e| logln!("trade site link failed: {e}"))?;
    logln!("trade site opened in the browser for {league:?}: {query}");
    crate::platform::open_in_browser(&url).then_some(()).ok_or_else(|| "The browser could not be opened.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const TEST_CONTACT: &str = "https://example.org/exiles-friend";

    /// A site on this PC that gives the same answer to each connection, and
    /// what it received. Nothing in these tests is sent to pathofexile.com.
    fn fake_site(answer: &'static str) -> (Site, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, received) = (count.clone(), requests.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                seen.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
                        _ => break,
                    }
                }
                received.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        (Site { host, contact: TEST_CONTACT, https_only: false }, count, requests)
    }

    fn ok(body: &str) -> &'static str {
        Box::leak(format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_boxed_str())
    }

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    /// The limiters are shared by all tests; each test that sends starts fresh.
    static SENDING: Mutex<()> = Mutex::new(());
    fn fresh_limits() -> std::sync::MutexGuard<'static, ()> {
        let guard = SENDING.lock().unwrap_or_else(|e| e.into_inner());
        *LIMITS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        guard
    }

    #[test]
    fn the_exchange_link_is_the_trade_sites_own_page() {
        let url = trade_exchange_url("Rise of the Abyssal", "gnawed-jawbone").unwrap();
        assert!(url.starts_with("https://www.pathofexile.com/trade2/exchange/poe2/Rise%20of%20the%20Abyssal?q=%7B%22exchange%22"), "{url}");
        assert!(url.contains("gnawed-jawbone") && url.contains("exalted"), "{url}");
        assert!(trade_exchange_url("Standard", "exalted").unwrap().contains("divine"));
        assert!(trade_exchange_url("Standard", "a/b").is_err());
        assert!(trade_exchange_url("../x", "divine").is_err());
    }

    #[test]
    fn the_contact_is_the_public_repository() {
        assert_eq!(CONTACT, "https://github.com/playtinum/exiles-friend-overlay");
        let agent = Site::official().user_agent().unwrap();
        assert_eq!(agent, format!("ExilesFriend/{} (contact: {CONTACT})", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn a_build_without_a_contact_sends_nothing() {
        let _guard = fresh_limits();
        let (mut site, count, _) = fake_site(ok("{}"));
        site.contact = "  ";
        assert_eq!(block_on(site.search("Standard", &serde_json::json!({}))), Err(NOT_SET_UP.to_string()));
        assert_eq!(block_on(site.fetch("abc", &["x".to_string()])), Err(NOT_SET_UP.to_string()));
        assert_eq!(block_on(site.leagues()), Err(NOT_SET_UP.to_string()));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn identifies_itself_and_sends_no_cookie() {
        let _guard = fresh_limits();
        let (site, count, requests) = fake_site(ok(r#"{"id":"abc","total":1,"result":["x"]}"#));
        let result = block_on(site.search("Rise of the Abyssal", &serde_json::json!({ "query": {} }))).unwrap();
        assert_eq!(result["id"], "abc");
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let request = requests.lock().unwrap()[0].to_ascii_lowercase();
        assert!(request.starts_with("post /api/trade2/search/poe2/rise%20of%20the%20abyssal http/1.1"), "{request}");
        let version = env!("CARGO_PKG_VERSION");
        assert!(request.contains(&format!("user-agent: exilesfriend/{version} (contact: {TEST_CONTACT})")), "{request}");
        assert!(!request.contains("cookie") && !request.contains("poesessid") && !request.contains("authorization"));
        // No registration with GGG to claim, no browser to pretend to be.
        assert!(!request.contains("oauth") && !request.contains("mozilla"));
    }

    #[test]
    fn fetch_asks_for_the_ids_and_returns_the_listings() {
        let _guard = fresh_limits();
        let (site, _, requests) = fake_site(ok(r#"{"result":[{"id":"x"},{"id":"y"}]}"#));
        let listings = block_on(site.fetch("Search-1_a", &["x".to_string(), "y".to_string()])).unwrap();
        assert_eq!(listings.as_array().unwrap().len(), 2);
        assert!(requests.lock().unwrap()[0].starts_with("GET /api/trade2/fetch/x,y?query=Search-1_a HTTP/1.1"));
    }

    #[test]
    fn a_429_blocks_that_kind_of_request_and_nothing_is_retried() {
        let _guard = fresh_limits();
        let (site, count, _) = fake_site("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 77\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
        let query = serde_json::json!({});
        assert_eq!(block_on(site.search("Standard", &query)), Err("wait:77".to_string()));
        let again = block_on(site.search("Standard", &query)).unwrap_err();
        assert!(again.starts_with("wait:"), "{again}");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_sixth_quick_search_is_not_sent() {
        let _guard = fresh_limits();
        let (site, count, _) = fake_site(ok(r#"{"id":"abc","total":0,"result":[]}"#));
        let query = serde_json::json!({});
        let mut sent = 0;
        for _ in 0..6 {
            match block_on(site.search("Standard", &query)) {
                Ok(_) => sent += 1,
                Err(e) => assert!(e.starts_with("wait:"), "{e}"),
            }
        }
        // 5 in 10 s with one of margin: four go out, then the app waits.
        assert_eq!(sent, 4);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(count.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn the_sites_limits_replace_the_first_ones() {
        let _guard = fresh_limits();
        let (site, count, _) = fake_site(
            "HTTP/1.1 200 OK\r\nX-Rate-Limit-Rules: Ip\r\nX-Rate-Limit-Ip: 3:10:60\r\nX-Rate-Limit-Ip-State: 1:10:0\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}",
        );
        let query = serde_json::json!({});
        assert!(block_on(site.search("Standard", &query)).is_ok());
        assert!(block_on(site.search("Standard", &query)).is_ok());
        assert!(block_on(site.search("Standard", &query)).unwrap_err().starts_with("wait:"));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn errors_are_told_in_the_sites_words_or_fixed_ones() {
        assert_eq!(read(200, br#"{"a":1}"#).unwrap()["a"], 1);
        assert_eq!(read(400, br#"{"error":{"code":2,"message":"Unknown league"}}"#), Err("The trade site answered 400: Unknown league".into()));
        assert_eq!(read(503, b"<html>"), Err("The trade site answered 503.".into()));
        let _guard = fresh_limits();
        // Nobody listens here: no answer.
        let site = Site { host: "http://127.0.0.1:9".into(), contact: TEST_CONTACT, https_only: false };
        assert_eq!(block_on(site.search("Standard", &serde_json::json!({}))), Err(NO_ANSWER.to_string()));
    }

    #[test]
    fn the_official_site_is_https_only() {
        let site = Site::official();
        assert_eq!(site.host, "https://www.pathofexile.com");
        assert!(site.https_only);
    }

    #[test]
    fn only_plain_ids_are_fetched() {
        let ids = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(check_ids("abcDEF123", &ids(&["a-b_c", "0"])).is_ok());
        assert!(check_ids("abc", &ids(&[])).is_err());
        assert!(check_ids("abc", &ids(&["x"; 11])).is_err());
        assert!(check_ids("abc", &ids(&["x"; 10])).is_ok());
        // As the site answers: a long search id, 64-character listing ids.
        assert!(check_ids(&"H4sIAAAA_-".repeat(40), &ids(&[&"5e96f597".repeat(8)])).is_ok());
        assert!(check_ids(&"a".repeat(SEARCH_ID_MAX + 1), &ids(&["x"])).is_err());
        assert!(check_ids("abc", &ids(&[&"a".repeat(LISTING_ID_MAX + 1)])).is_err());
        for bad in ["", "a/b", "a?b", "a b", "a,b", "../x", "a%2f", "ä"] {
            assert!(check_ids("abc", &ids(&[bad])).is_err(), "{bad:?}");
            assert!(check_ids(bad, &ids(&["x"])).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_browser_only_gets_the_trade_sites_search_address() {
        let query = serde_json::json!({ "query": { "name": "a&b=c#d" } });
        let url = trade_site_url("Conquerors of Wraeclast", &query).unwrap();
        assert!(url.starts_with("https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast?q=%7B"), "{url}");
        for league in ["../../evil", "..", "https://evil.example/", "a/b", "a\\b", "a\nb"] {
            assert_eq!(trade_site_url(league, &query), Err("bad league".to_string()), "{league:?}");
        }
        for league in ["x?y=1", "a#b", "x@evil.example", "a&q=1", "a%2Fb"] {
            let url = trade_site_url(league, &query).unwrap();
            let rest = url.strip_prefix("https://www.pathofexile.com/trade2/search/poe2/").expect(&url);
            let (path, q) = rest.split_once("?q=").expect(&url);
            for part in [path, q] {
                assert!(part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~%".contains(c)), "{url}");
            }
        }
        assert!(trade_site_url("", &query).is_err());
        assert!(trade_site_url("  ", &query).is_err());
        assert!(trade_site_url("Standard", &serde_json::json!("x")).is_err());
    }

    #[test]
    fn leagues_are_the_poe2_ones() {
        let json = serde_json::json!({ "result": [
            { "id": "Standard", "realm": "poe2", "text": "Standard" },
            { "id": "HC Standard", "realm": "poe2", "text": "Hardcore" },
            { "id": "Mercenaries", "realm": "pc", "text": "Mercenaries" },
            { "id": "", "realm": "poe2", "text": "empty" },
            { "realm": "poe2" },
            { "id": "NoText", "realm": "poe2" },
        ] });
        let ids: Vec<_> = leagues_of(&json).into_iter().map(|l| (l.id, l.text)).collect();
        assert_eq!(ids, [("Standard".into(), "Standard".into()), ("HC Standard".into(), "Hardcore".into()), ("NoText".into(), "NoText".into())]);
        assert!(leagues_of(&serde_json::json!({ "error": 1 })).is_empty());
    }
}
