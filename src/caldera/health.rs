//! `/health` 探测：按字段判定状态，不依赖 HTTP 200。
//!
//! v0.7.3 实测：加载中默认仍 200 且 `loaded:false`，`--health-loading 503` 才 503；
//! 注册阶段 503 `{"status":"starting"}`；进度字段为 `percent`（文档亦写 `load.percent`）。

use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HealthInfo {
    pub loaded: bool,
    pub loading: bool,
    pub percent: Option<f32>,
    pub model: Option<String>,
    pub swapping: bool,
    pub api_key: bool,
    pub status: String,
}

#[derive(Debug, Clone)]
pub enum ProbeOutcome {
    /// 文本来自 `/health`（常见 200，加载中可能是 503 `--health-loading 503`）。
    Info(HealthInfo),
    /// 启动注册阶段 503 `status: starting`。
    Starting,
    /// 连接失败/超时/非预期载荷。
    Unreachable,
}

#[derive(Deserialize)]
struct HealthJson {
    #[serde(default)]
    status: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    loaded: bool,
    #[serde(default)]
    loading: bool,
    #[serde(default)]
    percent: Option<f32>,
    #[serde(default)]
    swap: Option<serde_json::Value>,
    #[serde(default)]
    api_key: bool,
    /// 兼容文档字段 `load.percent`。
    #[serde(default)]
    load: Option<LoadNested>,
}

#[derive(Deserialize)]
struct LoadNested {
    #[serde(default)]
    percent: Option<f32>,
}

fn json_to_info(v: serde_json::Value) -> Option<HealthInfo> {
    let raw: HealthJson = serde_json::from_value(v).ok()?;
    let percent = raw.percent.or_else(|| raw.load.as_ref().and_then(|l| l.percent));
    let swapping = match &raw.swap {
        None => false,
        Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Object(m)) => !m.is_empty(),
        Some(serde_json::Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    Some(HealthInfo {
        loaded: raw.loaded,
        loading: raw.loading,
        percent,
        model: raw.model,
        swapping,
        api_key: raw.api_key,
        status: raw.status,
    })
}

/// 同步探活（~0.6–0.9s 超时，调用方应按节流频率调用）。
pub fn probe(host: &str, port: u16) -> ProbeOutcome {
    use crate::caldera::command::probe_host;
    let p_host = probe_host(host);
    let host_part = if p_host.contains(':') && !p_host.starts_with('[') {
        format!("[{}]", p_host)
    } else {
        p_host.to_string()
    };
    let url = format!("http://{}:{}/health", host_part, port);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_millis(400)))
        .timeout_recv_response(Some(Duration::from_millis(800)))
        .timeout_recv_body(Some(Duration::from_millis(400)))
        .http_status_as_error(false)
        .build()
        .into();
    let resp = match agent.get(&url).call() {
        Ok(r) => r,
        Err(_) => return ProbeOutcome::Unreachable,
    };
    let status_code = resp.status().as_u16();
    let body = match resp.into_body().read_to_string() {
        Ok(b) => b,
        Err(_) => return ProbeOutcome::Unreachable,
    };
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return ProbeOutcome::Unreachable,
    };
    if let Some(info) = json_to_info(value.clone()) {
        if info.status == "starting" && status_code == 503 {
            return ProbeOutcome::Starting;
        }
        return ProbeOutcome::Info(info);
    }
    if status_code == 503 {
        ProbeOutcome::Starting
    } else {
        ProbeOutcome::Unreachable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_loaded_and_percent() {
        let v = serde_json::json!({"status":"ok","loaded":true,"loading":false,"percent":42.5,"api_key":false});
        let info = json_to_info(v).unwrap();
        assert!(info.loaded && !info.loading);
        assert_eq!(info.percent, Some(42.5));
    }

    #[test]
    fn parses_loading_with_nested_load_percent() {
        let v = serde_json::json!({"status":"ok","loaded":false,"loading":true,"load":{"percent":10.0}});
        let info = json_to_info(v).unwrap();
        assert!(!info.loaded && info.loading);
        assert_eq!(info.percent, Some(10.0));
    }

    #[test]
    fn swap_detection() {
        let v = serde_json::json!({"status":"ok","loaded":true,"swap":{"from":"a","to":"b"}});
        assert!(json_to_info(v).unwrap().swapping);
        let v = serde_json::json!({"status":"ok","loaded":true,"swap":null});
        assert!(!json_to_info(v).unwrap().swapping);
    }
}
