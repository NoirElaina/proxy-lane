use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub fn diagnose(proxy_url: &str, address: &str, probe_url: &str) -> Result<String, String> {
    let socket = address
        .to_socket_addrs()
        .map_err(|error| format!("代理地址解析失败：{error}"))?
        .next()
        .ok_or("代理地址没有可用 IP")?;

    TcpStream::connect_timeout(&socket, Duration::from_secs(3))
        .map_err(|error| format!("代理端口不可连接（{address}）：{error}"))?;

    let proxy = ureq::Proxy::new(proxy_url).map_err(|error| format!("代理配置无效：{error}"))?;
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build();

    match agent.get(probe_url).call() {
        Ok(response) => Ok(format!(
            "代理端口正常；目标返回 HTTP {}，TLS 与请求链路正常",
            response.status()
        )),
        Err(ureq::Error::Status(status, _)) => Ok(format!(
            "代理端口正常；目标返回 HTTP {status}，TLS 与请求链路正常（状态码符合未登录探测预期）"
        )),
        Err(ureq::Error::Transport(error)) => Err(format!("代理端口正常，但目标连接失败：{error}")),
    }
}
