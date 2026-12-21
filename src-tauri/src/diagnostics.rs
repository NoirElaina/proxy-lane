use serde::{Deserialize, Serialize};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpPurityInfo {
    pub ip: String,
    pub country: Option<String>,
    pub country_code: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub isp: Option<String>,
    pub org: Option<String>,
    pub asn: Option<String>,
    pub is_residential: Option<bool>,
    pub is_datacenter: Option<bool>,
    pub is_proxy: Option<bool>,
    pub is_vpn: Option<bool>,
    pub is_tor: Option<bool>,
    pub is_mobile: Option<bool>,
    pub risk_score: Option<u32>,
    pub alt_country_code: Option<String>,
    pub is_broadcast: bool,
    pub purity_level: String,
    pub purity_label: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInspectResult {
    pub proxy_reachable: bool,
    pub proxy_latency_ms: Option<u64>,
    pub target_ok: bool,
    pub target_status: Option<u16>,
    pub target_latency_ms: Option<u64>,
    pub target_message: String,
    pub ip_info: Option<IpPurityInfo>,
    pub ip_error: Option<String>,
}

pub fn diagnose(proxy_url: &str, address: &str, probe_url: &str) -> Result<String, String> {
    let report = inspect(proxy_url, address, probe_url)?;
    if !report.proxy_reachable {
        return Err(report.target_message);
    }
    if report.target_ok {
        Ok(report.target_message)
    } else {
        Err(report.target_message)
    }
}

pub fn inspect(
    proxy_url: &str,
    address: &str,
    probe_url: &str,
) -> Result<NetworkInspectResult, String> {
    let socket = address
        .to_socket_addrs()
        .map_err(|error| format!("代理地址解析失败：{error}"))?
        .next()
        .ok_or("代理地址没有可用 IP")?;

    let tcp_start = Instant::now();
    if TcpStream::connect_timeout(&socket, Duration::from_secs(3)).is_err() {
        return Ok(NetworkInspectResult {
            proxy_reachable: false,
            proxy_latency_ms: None,
            target_ok: false,
            target_status: None,
            target_latency_ms: None,
            target_message: format!("本地代理端口不可连接（{address}），请确认代理软件已启动。"),
            ip_info: None,
            ip_error: Some("本地代理端口未连通，无法检测出口 IP".into()),
        });
    }
    let proxy_latency_ms = tcp_start.elapsed().as_millis() as u64;

    let proxy_for_target =
        ureq::Proxy::new(proxy_url).map_err(|error| format!("代理配置无效：{error}"))?;
    let proxy_for_ipquery =
        ureq::Proxy::new(proxy_url).map_err(|error| format!("代理配置无效：{error}"))?;
    let proxy_for_ipapi =
        ureq::Proxy::new(proxy_url).map_err(|error| format!("代理配置无效：{error}"))?;
    let proxy_for_ippure =
        ureq::Proxy::new(proxy_url).map_err(|error| format!("代理配置无效：{error}"))?;

    let (target_res, ipquery_res, ipapi_res, ippure_res) = std::thread::scope(|scope| {
        let t_handle = scope.spawn(move || probe_target(proxy_for_target, probe_url));
        let q_handle = scope.spawn(move || fetch_ipquery(proxy_for_ipquery));
        let a_handle = scope.spawn(move || fetch_ip_api(proxy_for_ipapi));
        let p_handle = scope.spawn(move || fetch_ippure(proxy_for_ippure));
        (
            t_handle
                .join()
                .unwrap_or_else(|_| (false, None, None, "目标探测异常".to_string())),
            q_handle.join().unwrap_or_else(|_| Err("探测异常".into())),
            a_handle.join().unwrap_or_else(|_| Err("探测异常".into())),
            p_handle.join().unwrap_or_else(|_| Err("探测异常".into())),
        )
    });

    let (target_ok, target_status, target_latency_ms, target_message) = target_res;
    let (ip_info, ip_error) = merge_ip_intelligence(ipquery_res, ipapi_res, ippure_res);

    Ok(NetworkInspectResult {
        proxy_reachable: true,
        proxy_latency_ms: Some(proxy_latency_ms),
        target_ok,
        target_status,
        target_latency_ms,
        target_message,
        ip_info,
        ip_error,
    })
}

fn summarize_error_reason(raw: &str) -> &'static str {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("502") {
        "上游节点不可用（502）"
    } else if lower.contains("503") || lower.contains("504") {
        "上游节点超时或不可用"
    } else if lower.contains("timed out") || lower.contains("timeout") {
        "连接超时"
    } else if lower.contains("unexpected end of file")
        || lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("handshake")
    {
        "TLS 握手中断（当前代理节点可能已断连或被阻断）"
    } else if lower.contains("connection refused") {
        "连接被拒绝"
    } else if lower.contains("dns") || lower.contains("resolve") {
        "域名解析失败"
    } else {
        "网络请求失败"
    }
}

fn probe_target(
    proxy: ureq::Proxy,
    probe_url: &str,
) -> (bool, Option<u16>, Option<u64>, String) {
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build();

    let start = Instant::now();
    match agent.get(probe_url).call() {
        Ok(response) => {
            let ms = start.elapsed().as_millis() as u64;
            let status = response.status();
            (
                true,
                Some(status),
                Some(ms),
                format!("HTTP {status} · {ms} ms，链路与 TLS 正常"),
            )
        }
        Err(ureq::Error::Status(status, _)) => {
            let ms = start.elapsed().as_millis() as u64;
            let ok = status != 403 && status != 451 && status < 500;
            let msg = if status == 403 || status == 451 {
                format!("HTTP {status} · {ms} ms，目标返回访问受限（可能受地区或风控限制）")
            } else if status >= 500 {
                format!("HTTP {status} · {ms} ms，目标或代理节点返回服务端异常")
            } else {
                format!("HTTP {status} · {ms} ms，TLS 链路正常（未登录探测预期状态码）")
            };
            (ok, Some(status), Some(ms), msg)
        }
        Err(ureq::Error::Transport(error)) => {
            let reason = summarize_error_reason(&error.to_string());
            (
                false,
                None,
                None,
                format!("本地代理端口已连通，但访问目标失败：{reason}"),
            )
        }
    }
}

#[derive(Debug, Deserialize)]
struct IpQueryResponse {
    ip: String,
    isp: Option<IpQueryIsp>,
    location: Option<IpQueryLocation>,
    risk: Option<IpQueryRisk>,
}

#[derive(Debug, Deserialize)]
struct IpQueryIsp {
    asn: Option<String>,
    org: Option<String>,
    isp: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IpQueryLocation {
    country: Option<String>,
    country_code: Option<String>,
    state: Option<String>,
    city: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IpQueryRisk {
    is_mobile: Option<bool>,
    is_vpn: Option<bool>,
    is_tor: Option<bool>,
    is_proxy: Option<bool>,
    is_datacenter: Option<bool>,
    risk_score: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IpApiComResponse {
    status: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    region_name: Option<String>,
    city: Option<String>,
    isp: Option<String>,
    org: Option<String>,
    #[serde(rename = "as")]
    as_field: Option<String>,
    mobile: Option<bool>,
    proxy: Option<bool>,
    hosting: Option<bool>,
    query: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IpPureResponse {
    ip: String,
    asn: Option<u64>,
    as_organization: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    region: Option<String>,
    city: Option<String>,
    fraud_score: Option<u32>,
    is_residential: Option<bool>,
    is_broadcast: Option<bool>,
}

fn fetch_ipquery(proxy: ureq::Proxy) -> Result<IpQueryResponse, String> {
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let resp = agent
        .get("https://api.ipquery.io/?format=json")
        .call()
        .map_err(|e| summarize_error_reason(&e.to_string()).to_string())?;
    let body = resp
        .into_string()
        .map_err(|_| "响应读取失败".to_string())?;
    serde_json::from_str::<IpQueryResponse>(&body).map_err(|_| "响应解析失败".to_string())
}

fn fetch_ip_api(proxy: ureq::Proxy) -> Result<IpApiComResponse, String> {
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let resp = agent
        .get("http://ip-api.com/json/?fields=status,country,countryCode,regionName,city,isp,org,as,hosting,proxy,mobile,query")
        .call()
        .map_err(|e| summarize_error_reason(&e.to_string()).to_string())?;
    let body = resp
        .into_string()
        .map_err(|_| "响应读取失败".to_string())?;
    let parsed =
        serde_json::from_str::<IpApiComResponse>(&body).map_err(|_| "响应解析失败".to_string())?;
    if parsed.status.as_deref() != Some("success") {
        return Err("接口返回非成功状态".into());
    }
    Ok(parsed)
}

fn fetch_ippure(proxy: ureq::Proxy) -> Result<IpPureResponse, String> {
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let resp = agent
        .get("https://my.ippure.com/v1/info")
        .call()
        .map_err(|e| summarize_error_reason(&e.to_string()).to_string())?;
    let body = resp
        .into_string()
        .map_err(|_| "响应读取失败".to_string())?;
    serde_json::from_str::<IpPureResponse>(&body).map_err(|_| "响应解析失败".to_string())
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let trimmed = v.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

fn merge_ip_intelligence(
    ipquery: Result<IpQueryResponse, String>,
    ipapi: Result<IpApiComResponse, String>,
    ippure: Result<IpPureResponse, String>,
) -> (Option<IpPurityInfo>, Option<String>) {
    let mut sources = Vec::new();
    let p = ippure.as_ref().ok();
    let q = ipquery.as_ref().ok();
    let a = ipapi.as_ref().ok();

    if p.is_some() {
        sources.push("ippure.com".to_string());
    }
    if q.is_some() {
        sources.push("ipquery.io".to_string());
    }
    if a.is_some() {
        sources.push("ip-api.com".to_string());
    }

    if sources.is_empty() {
        let mut reasons: Vec<&str> = Vec::new();
        for err in [ippure.err(), ipquery.err(), ipapi.err()].into_iter().flatten() {
            let reason = summarize_error_reason(&err);
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        let summary = if reasons.is_empty() {
            "所有出口 IP 检测接口均不可达，请检查当前代理节点状态。".to_string()
        } else {
            format!(
                "无法获取出口 IP：{}。请检查 Clash 当前所选节点是否在线。",
                reasons.join(" / ")
            )
        };
        return (None, Some(summary));
    }

    let ip = p
        .map(|r| r.ip.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| a.and_then(|r| non_empty(r.query.clone())))
        .or_else(|| q.map(|r| r.ip.trim().to_string()))
        .unwrap_or_default();

    let p_cc = p.and_then(|r| non_empty(r.country_code.clone()));
    let a_cc = a.and_then(|r| non_empty(r.country_code.clone()));
    let q_cc = q.and_then(|r| {
        r.location
            .as_ref()
            .and_then(|l| non_empty(l.country_code.clone()))
    });

    let country = p
        .and_then(|r| non_empty(r.country.clone()))
        .or_else(|| a.and_then(|r| non_empty(r.country.clone())))
        .or_else(|| {
            q.and_then(|r| r.location.as_ref().and_then(|l| non_empty(l.country.clone())))
        });
    let country_code = p_cc.clone().or_else(|| a_cc.clone()).or_else(|| q_cc.clone());
    let region = p
        .and_then(|r| non_empty(r.region.clone()))
        .or_else(|| a.and_then(|r| non_empty(r.region_name.clone())))
        .or_else(|| {
            q.and_then(|r| r.location.as_ref().and_then(|l| non_empty(l.state.clone())))
        });
    let city = p
        .and_then(|r| non_empty(r.city.clone()))
        .or_else(|| a.and_then(|r| non_empty(r.city.clone())))
        .or_else(|| {
            q.and_then(|r| r.location.as_ref().and_then(|l| non_empty(l.city.clone())))
        });

    let alt_country_code = [a_cc.as_deref(), q_cc.as_deref(), p_cc.as_deref()]
        .into_iter()
        .flatten()
        .find(|&cc| {
            country_code
                .as_deref()
                .is_some_and(|primary| !primary.eq_ignore_ascii_case(cc))
        })
        .map(ToOwned::to_owned);

    let is_broadcast =
        p.and_then(|r| r.is_broadcast) == Some(true) || alt_country_code.is_some();

    let isp = a
        .and_then(|r| non_empty(r.isp.clone()))
        .or_else(|| q.and_then(|r| r.isp.as_ref().and_then(|i| non_empty(i.isp.clone()))))
        .or_else(|| p.and_then(|r| non_empty(r.as_organization.clone())));
    let org = p
        .and_then(|r| non_empty(r.as_organization.clone()))
        .or_else(|| a.and_then(|r| non_empty(r.org.clone())))
        .or_else(|| q.and_then(|r| r.isp.as_ref().and_then(|i| non_empty(i.org.clone()))));
    let asn = p
        .and_then(|r| r.asn.map(|n| format!("AS{n}")))
        .or_else(|| q.and_then(|r| r.isp.as_ref().and_then(|i| non_empty(i.asn.clone()))))
        .or_else(|| {
            a.and_then(|r| non_empty(r.as_field.clone()))
                .and_then(|s| s.split_whitespace().next().map(ToOwned::to_owned))
        });

    let is_residential = p.and_then(|r| r.is_residential);
    let is_datacenter = combine_bool(
        q.and_then(|r| r.risk.as_ref().and_then(|k| k.is_datacenter)),
        a.and_then(|r| r.hosting),
    );
    let is_proxy = combine_bool(
        q.and_then(|r| r.risk.as_ref().and_then(|k| k.is_proxy)),
        a.and_then(|r| r.proxy),
    );
    let is_vpn = q.and_then(|r| r.risk.as_ref().and_then(|k| k.is_vpn));
    let is_tor = q.and_then(|r| r.risk.as_ref().and_then(|k| k.is_tor));
    let is_mobile = combine_bool(
        q.and_then(|r| r.risk.as_ref().and_then(|k| k.is_mobile)),
        a.and_then(|r| r.mobile),
    );

    let risk_score = match (
        p.and_then(|r| r.fraud_score),
        q.and_then(|r| r.risk.as_ref().and_then(|k| k.risk_score)),
    ) {
        (Some(s1), Some(s2)) => Some(s1.max(s2)),
        (Some(s1), None) => Some(s1),
        (None, Some(s2)) => Some(s2),
        (None, None) => None,
    };

    let (purity_level, purity_label) = classify_purity(
        is_residential,
        is_datacenter,
        is_proxy,
        is_vpn,
        is_tor,
        is_mobile,
        is_broadcast,
        risk_score,
    );

    (
        Some(IpPurityInfo {
            ip,
            country,
            country_code,
            region,
            city,
            isp,
            org,
            asn,
            is_residential,
            is_datacenter,
            is_proxy,
            is_vpn,
            is_tor,
            is_mobile,
            risk_score,
            alt_country_code,
            is_broadcast,
            purity_level: purity_level.to_string(),
            purity_label: purity_label.to_string(),
            sources,
        }),
        None,
    )
}

fn combine_bool(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x || y),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn classify_purity(
    is_residential: Option<bool>,
    is_datacenter: Option<bool>,
    is_proxy: Option<bool>,
    is_vpn: Option<bool>,
    is_tor: Option<bool>,
    is_mobile: Option<bool>,
    is_broadcast: bool,
    risk_score: Option<u32>,
) -> (&'static str, &'static str) {
    let score = risk_score.unwrap_or(0);
    if is_tor == Some(true) || score >= 60 {
        return ("high_risk", "高风险 · 极易触发风控");
    }
    if is_proxy == Some(true) || is_vpn == Some(true) || score >= 35 {
        return if is_datacenter == Some(true) {
            ("risky", "机房代理 · 较易风控")
        } else {
            ("risky", "代理标记 · 注意风控")
        };
    }
    if is_datacenter == Some(true) || is_broadcast {
        return ("moderate", "机房 / 广播 IP · 中等纯净");
    }
    if is_residential == Some(false) || score >= 20 {
        return ("moderate", "非住宅 / 商宽 IP · 中等纯净");
    }
    if is_mobile == Some(true) {
        return ("clean", "高纯净 · 移动网络");
    }
    ("clean", "高纯净 · 原生住宅")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_ip_purity_with_ippure_signals() {
        assert_eq!(
            classify_purity(
                Some(true),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                false,
                Some(5),
            ),
            ("clean", "高纯净 · 原生住宅")
        );
        assert_eq!(
            classify_purity(
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                Some(false),
                false,
                Some(22),
            ),
            ("moderate", "非住宅 / 商宽 IP · 中等纯净")
        );
        assert_eq!(
            classify_purity(
                Some(false),
                Some(true),
                Some(true),
                Some(false),
                Some(false),
                Some(false),
                true,
                Some(0),
            ),
            ("risky", "机房代理 · 较易风控")
        );
        assert_eq!(
            classify_purity(
                Some(false),
                Some(true),
                Some(false),
                Some(false),
                Some(true),
                Some(false),
                false,
                Some(0),
            ),
            ("high_risk", "高风险 · 极易触发风控")
        );
    }

    #[test]
    fn summarizes_raw_transport_errors_cleanly() {
        assert_eq!(
            summarize_error_reason("https://example.com: tls connection init failed: unexpected end of file"),
            "TLS 握手中断（当前代理节点可能已断连或被阻断）"
        );
        assert_eq!(
            summarize_error_reason("http://ip-api.com/json: status code 502"),
            "上游节点不可用（502）"
        );
    }
}
