//! 用量显示币种的汇率拉取（使用 ureq，并支持当前配置的 Clash 代理与直连回退）

use crate::config::Settings;
use crate::error::AppError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

pub const TARGET_CURRENCIES: [&str; 6] = ["CNY", "EUR", "JPY", "TWD", "TRY", "KRW"];

const OPEN_ER_API_URL: &str = "https://open.er-api.com/v6/latest/USD";
const FLOATRATES_URL: &str = "https://www.floatrates.com/daily/usd.json";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedExchangeRates {
    pub rates: BTreeMap<String, f64>,
    pub fetched_at: i64,
    pub source: String,
}

#[derive(Deserialize)]
struct OpenErApiResponse {
    result: Option<String>,
    rates: Option<BTreeMap<String, f64>>,
}

fn pick_target_rates(raw: impl IntoIterator<Item = (String, f64)>) -> BTreeMap<String, f64> {
    raw.into_iter()
        .filter_map(|(code, rate)| {
            let code = code.to_ascii_uppercase();
            let usable =
                TARGET_CURRENCIES.contains(&code.as_str()) && rate.is_finite() && rate > 0.0;
            usable.then_some((code, rate))
        })
        .collect()
}

pub fn parse_open_er_api(body: &str) -> Option<BTreeMap<String, f64>> {
    let parsed: OpenErApiResponse = serde_json::from_str(body).ok()?;
    if parsed.result.as_deref() != Some("success") {
        return None;
    }
    let rates = pick_target_rates(parsed.rates?);
    (!rates.is_empty()).then_some(rates)
}

pub fn parse_floatrates(body: &str) -> Option<BTreeMap<String, f64>> {
    let parsed: BTreeMap<String, serde_json::Value> = serde_json::from_str(body).ok()?;
    let rates = pick_target_rates(parsed.into_iter().filter_map(|(code, entry)| {
        let raw = entry.get("rate")?;
        let rate = raw.as_f64().or_else(|| raw.as_str()?.trim().parse().ok())?;
        Some((code, rate))
    }));
    (!rates.is_empty()).then_some(rates)
}

pub(crate) fn build_http_agent() -> ureq::Agent {
    let (settings, _) = Settings::load();
    let proxy_url = format!("http://{}:{}", settings.proxy_host, settings.proxy_port);
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(REQUEST_TIMEOUT);
    if let Ok(proxy) = ureq::Proxy::new(&proxy_url) {
        builder = builder.proxy(proxy);
    }
    builder.build()
}

fn fetch_source(
    agent: &ureq::Agent,
    url: &str,
    parser: fn(&str) -> Option<BTreeMap<String, f64>>,
) -> Result<BTreeMap<String, f64>, String> {
    let response = match agent.get(url).call() {
        Ok(resp) => resp,
        Err(ureq::Error::Transport(_)) => {
            // 代理未运行或不可达时回退直连
            ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout(REQUEST_TIMEOUT)
                .build()
                .get(url)
                .call()
                .map_err(|err| err.to_string())?
        }
        Err(err) => return Err(err.to_string()),
    };
    let status = response.status();
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let body = response.into_string().map_err(|err| err.to_string())?;
    parser(&body).ok_or_else(|| "返回内容无法解析".to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

struct RateSource {
    name: &'static str,
    url: &'static str,
    parse: fn(&str) -> Option<BTreeMap<String, f64>>,
}

pub fn fetch_usd_rates_blocking() -> Result<FetchedExchangeRates, AppError> {
    let agent = build_http_agent();
    let sources = [
        RateSource {
            name: "open.er-api.com",
            url: OPEN_ER_API_URL,
            parse: parse_open_er_api,
        },
        RateSource {
            name: "floatrates.com",
            url: FLOATRATES_URL,
            parse: parse_floatrates,
        },
    ];

    let mut failures = Vec::new();
    for source in sources {
        match fetch_source(&agent, source.url, source.parse) {
            Ok(rates) => {
                return Ok(FetchedExchangeRates {
                    rates,
                    fetched_at: now_ms(),
                    source: source.name.to_string(),
                });
            }
            Err(err) => failures.push(format!("{}: {err}", source.name)),
        }
    }

    Err(AppError::Message(format!(
        "获取汇率失败（{}）",
        failures.join("；")
    )))
}
