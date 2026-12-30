//! Prices of Currency-like Items from poe.ninja's public economy overview
//! (spec 0007, part 3; ADR 0008). After LazyPoe2's `prices.rs` (GPL-3.0,
//! ADR 0005), without its league list and background refresh.
//!
//! - Only `https://poe.ninja/poe2/api/economy/exchange/current/overview`, only
//!   while `Currency prices from poe.ninja` is switched on, and only on a
//!   command from the Price Check window (a key press or a click of the user).
//! - One request gives one category; its answer is kept in memory for 30
//!   minutes per League and category, so a second check sends nothing.
//! - No cookie is set or kept, redirects are not followed, nothing is retried.
//! - poe.ninja learns the IP address, the League and the category: not the Item.

use crate::live::{self, SharedState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HOST: &str = "https://poe.ninja";
/// poe.ninja's PoE2 economy categories this tool asks for.
const CATEGORIES: [&str; 14] =
    ["Currency", "Fragments", "Abyss", "UncutGems", "Essences", "SoulCores", "Idols", "Runes", "Ritual", "Expedition", "Delirium", "Breach", "Verisium", "Forgemarks"];
const KEEP: Duration = Duration::from_secs(30 * 60);
const TIMEOUT: Duration = Duration::from_secs(15);

const OFF: &str = "Currency prices from poe.ninja are switched off.";
const NO_ANSWER: &str = "poe.ninja did not answer.";
const NO_PRICES: &str = "poe.ninja has no prices for this league.";
const UNREADABLE: &str = "poe.ninja's answer could not be read.";

struct Kept {
    at: Instant,
    /// Milliseconds since 1970, for the page's `… minutes ago`.
    fetched_at: u64,
    divine: f64,
    prices: Vec<Value>,
}

static KEPT: Mutex<Option<HashMap<(String, String), Kept>>> = Mutex::new(None);

/// Where requests go; tests point it at a local server.
struct Source {
    host: String,
    https_only: bool,
}

/// One overview as `(one divine orb in exalted orbs, [{ name, exalted, change7d? }])`.
///
/// The overview gives each Item's value in its primary currency and how many
/// of the other currencies one of the primary is worth (`core.rates`).
fn read_overview(json: &Value) -> Result<(f64, Vec<Value>), String> {
    let core = &json["core"];
    let primary = core["primary"].as_str().ok_or(UNREADABLE)?;
    let rate = |id: &str| if id == primary { Some(1.0) } else { core["rates"][id].as_f64().filter(|r| r.is_finite() && *r > 0.0) };
    let exalted = rate("exalted").ok_or(UNREADABLE)?;
    let divine = exalted / rate("divine").ok_or(UNREADABLE)?;
    let names: HashMap<&str, &str> =
        json["items"].as_array().ok_or(UNREADABLE)?.iter().filter_map(|i| Some((i["id"].as_str()?, i["name"].as_str()?))).collect();
    let prices = json["lines"]
        .as_array()
        .ok_or(UNREADABLE)?
        .iter()
        .filter_map(|line| {
            let name = names.get(line["id"].as_str()?)?;
            let value = line["primaryValue"].as_f64().filter(|v| v.is_finite() && *v > 0.0)?;
            let mut price = json!({ "name": name, "exalted": value * exalted });
            if let Some(change) = line["sparkline"]["totalChange"].as_f64().filter(|c| c.is_finite()) {
                price["change7d"] = json!(change);
            }
            Some(price)
        })
        .collect();
    Ok((divine, prices))
}

fn answer(league: &str, category: &str, kept: &Kept, cached: bool) -> Value {
    json!({ "league": league, "category": category, "fetchedAt": kept.fetched_at, "cached": cached, "divine": kept.divine, "prices": kept.prices })
}

impl Source {
    async fn get(&self, league: &str, category: &str) -> Result<Value, String> {
        let user_agent = crate::trade::user_agent().ok_or("Requests are not set up in this build.")?;
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .timeout(TIMEOUT)
            .https_only(self.https_only)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        let url = format!("{}/poe2/api/economy/exchange/current/overview?league={}&type={category}", self.host, crate::trade::urlencode(league));
        let started = Instant::now();
        let response = client.get(url).send().await.map_err(|e| {
            logln!("prices {category}: no answer after {} ms: {e}", started.elapsed().as_millis());
            NO_ANSWER.to_string()
        })?;
        let status = response.status();
        let body = response.bytes().await.map_err(|_| NO_ANSWER.to_string())?;
        logln!("prices {category} in {league:?}: {} in {} ms, {} bytes", status.as_u16(), started.elapsed().as_millis(), body.len());
        if !status.is_success() {
            return Err(format!("poe.ninja answered {}.", status.as_u16()));
        }
        serde_json::from_slice(&body).map_err(|_| UNREADABLE.to_string())
    }

    /// The prices of one category, from memory while they are younger than [`KEEP`].
    async fn prices(&self, league: &str, category: &str) -> Result<Value, String> {
        crate::trade::check_league(league)?;
        if !CATEGORIES.contains(&category) {
            return Err(format!("Unknown price category {category}."));
        }
        let key = (league.to_string(), category.to_string());
        {
            let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = kept.as_ref().and_then(|m| m.get(&key)).filter(|k| k.at.elapsed() < KEEP) {
                logln!("prices {category} in {league:?}: from memory, {} s old, {} prices", k.at.elapsed().as_secs(), k.prices.len());
                return Ok(answer(league, category, k, true));
            }
        }
        let (divine, prices) = read_overview(&self.get(league, category).await?).inspect_err(|e| logln!("prices {category}: {e}"))?;
        if prices.is_empty() {
            logln!("prices {category} in {league:?}: no prices in the answer");
            return Err(NO_PRICES.into());
        }
        logln!("prices {category} in {league:?}: {} prices, one divine orb is {divine:.1} exalted orbs", prices.len());
        let fetched_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let kept = Kept { at: Instant::now(), fetched_at, divine, prices };
        let result = answer(league, category, &kept, false);
        KEPT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, kept);
        Ok(result)
    }
}

/// The prices of one poe.ninja category in a League:
/// `{ league, category, fetchedAt, cached, divine, prices: [{ name, exalted, change7d? }] }`.
#[tauri::command]
pub async fn currency_prices(shared: tauri::State<'_, SharedState>, league: String, category: String) -> Result<Value, String> {
    if !live::lock(&shared).config.price_check.currency_prices {
        return Err(OFF.into());
    }
    let prices = Source { host: HOST.into(), https_only: true }.prices(&league, &category).await;
    if let Err(e) = &prices {
        logln!("prices {category} in {league:?} failed: {e}");
    }
    prices
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const ABYSS: &str = include_str!("../tests-data/poe-ninja-abyss.json");

    /// A server on this PC that gives the same answer to each connection, and
    /// what it received. Nothing in these tests is sent to poe.ninja.
    fn fake_source(status: &str, body: &str) -> (Source, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let answer = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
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
        (Source { host, https_only: false }, count, requests)
    }

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn reads_an_overview_into_exalted_prices() {
        let (divine, prices) = read_overview(&serde_json::from_str(ABYSS).unwrap()).unwrap();
        assert_eq!(divine, 378.7);
        assert_eq!(prices.len(), 15);
        let bone = prices.iter().find(|p| p["name"] == "Altered Collarbone").unwrap();
        assert!((bone["exalted"].as_f64().unwrap() - 1.24 * 378.7).abs() < 1e-9);
        assert_eq!(bone["change7d"], 63.79);
    }

    #[test]
    fn reads_an_overview_whose_primary_is_the_exalted_orb() {
        let json = json!({
            "core": { "primary": "exalted", "rates": { "divine": 0.0025, "chaos": 0.04 } },
            "items": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }, { "id": "c", "name": "C" }],
            "lines": [{ "id": "a", "primaryValue": 12.0 }, { "id": "b", "primaryValue": 0.0 }, { "id": "x", "primaryValue": 3.0 }, { "id": "c" }],
        });
        let (divine, prices) = read_overview(&json).unwrap();
        assert_eq!(divine, 400.0);
        // No price, a price of nothing and an Item without a name are left out.
        assert_eq!(prices, vec![json!({ "name": "A", "exalted": 12.0 })]);
    }

    #[test]
    fn an_answer_of_another_shape_is_an_error() {
        assert_eq!(read_overview(&json!({ "lines": [] })).unwrap_err(), UNREADABLE);
        assert_eq!(read_overview(&json!({ "core": { "primary": "divine", "rates": {} }, "items": [], "lines": [] })).unwrap_err(), UNREADABLE);
    }

    #[test]
    fn asks_once_and_then_answers_from_memory() {
        let (source, count, requests) = fake_source("200 OK", ABYSS);
        let first = block_on(source.prices("Test League One", "Abyss")).unwrap();
        assert_eq!((first["cached"].clone(), first["prices"].as_array().unwrap().len()), (json!(false), 15));
        let second = block_on(source.prices("Test League One", "Abyss")).unwrap();
        assert_eq!(second["cached"], true);
        assert_eq!(second["fetchedAt"], first["fetchedAt"]);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let request = requests.lock().unwrap()[0].to_lowercase();
        assert!(request.starts_with("get /poe2/api/economy/exchange/current/overview?league=test%20league%20one&type=abyss http/1.1"), "{request}");
        assert!(request.contains("user-agent: exilesfriend/"), "{request}");
        assert!(!request.contains("cookie"), "{request}");
    }

    #[test]
    fn a_failure_is_not_kept_and_not_retried() {
        let (source, count, _) = fake_source("503 Service Unavailable", "{}");
        assert_eq!(block_on(source.prices("Test League Two", "Abyss")).unwrap_err(), "poe.ninja answered 503.");
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let (source, _, _) = fake_source("200 OK", r#"{"core":{"primary":"divine","rates":{"exalted":300}},"items":[],"lines":[]}"#);
        assert_eq!(block_on(source.prices("Test League Two", "Abyss")).unwrap_err(), NO_PRICES);
    }

    #[test]
    fn sends_nothing_for_an_unknown_category_or_a_bad_league() {
        let (source, count, _) = fake_source("200 OK", ABYSS);
        assert!(block_on(source.prices("Test League Three", "Builds")).is_err());
        assert!(block_on(source.prices("../x", "Abyss")).is_err());
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
}
