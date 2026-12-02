use std::time::{Duration, Instant};

use futures_util::future::join_all;
use reqwest::{Client, Method};
use serde::Serialize;

use crate::config;

#[derive(Serialize)]
pub struct ProbeResult {
    pub name: String,
    pub url: String,
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct ProbesResponse {
    pub probes: Vec<ProbeResult>,
}

/// Probe all configured targets concurrently. Settings (probe list +
/// timeout) are read again on every call so operators can edit
/// ``~/.vigil-collector/settings.json`` without restarting. The read
/// happens on the blocking pool and never writes the file (see
/// ``config::peek_settings``). The timeout is applied per request, which
/// takes precedence over the shared client's.
pub async fn run(client: &Client) -> ProbesResponse {
    let settings = config::peek_settings_off_thread().await;
    let timeout = probe_timeout(settings.probe_timeout);

    let tasks = settings
        .probes
        .into_iter()
        .map(|p| probe_one(client, p.name, p.url, timeout));
    ProbesResponse {
        probes: join_all(tasks).await,
    }
}

/// How long each check may take, from the file's ``probe_timeout``. The
/// file can be edited by hand, so any number is accepted: one outside the
/// range Settings allows (0.1 to 120 s) is brought inside it, and one
/// that isn't a number at all (NaN, infinity) means the default 5 s.
/// ``Duration::from_secs_f64`` would panic on a negative, huge or
/// non-finite value, and a release build aborts on a panic.
fn probe_timeout(secs: f64) -> Duration {
    let secs = if secs.is_finite() {
        secs.clamp(config::MIN_PROBE_TIMEOUT, config::MAX_PROBE_TIMEOUT)
    } else {
        config::DEFAULT_PROBE_TIMEOUT
    };
    Duration::from_secs_f64(secs)
}

async fn probe_one(client: &Client, name: String, url: String, timeout: Duration) -> ProbeResult {
    let started = Instant::now();
    let response = client
        .request(Method::HEAD, &url)
        .timeout(timeout)
        .send()
        .await;

    let elapsed_ms = || started.elapsed().as_millis() as u64;

    let response = match response {
        Ok(r) if r.status().as_u16() == 405 => {
            // HEAD denied — fall back to GET. We don't read the body;
            // status + latency are all we care about.
            client
                .request(Method::GET, &url)
                .timeout(timeout)
                .send()
                .await
        }
        other => other,
    };

    match response {
        Ok(r) => {
            let code = r.status().as_u16();
            ProbeResult {
                name,
                url,
                ok: (200..400).contains(&code),
                status_code: Some(code),
                latency_ms: elapsed_ms(),
                error: None,
            }
        }
        Err(e) => ProbeResult {
            name,
            url,
            ok: false,
            status_code: e.status().map(|s| s.as_u16()),
            latency_ms: elapsed_ms(),
            error: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::probe_timeout;

    #[test]
    fn a_timeout_in_range_is_used_as_it_is() {
        assert_eq!(probe_timeout(5.0), Duration::from_secs(5));
        assert_eq!(probe_timeout(2.5), Duration::from_millis(2500));
        assert_eq!(probe_timeout(0.1), Duration::from_millis(100));
        assert_eq!(probe_timeout(120.0), Duration::from_secs(120));
    }

    #[test]
    fn any_hand_edited_timeout_becomes_a_duration_without_panicking() {
        let shortest = Duration::from_millis(100);
        let longest = Duration::from_secs(120);
        let default = Duration::from_secs(5);
        // Too short, zero or negative: the shortest Settings allows.
        assert_eq!(probe_timeout(0.01), shortest);
        assert_eq!(probe_timeout(0.0), shortest);
        assert_eq!(probe_timeout(-0.0), shortest);
        assert_eq!(probe_timeout(-3.0), shortest);
        assert_eq!(probe_timeout(f64::MIN), shortest);
        // Too long, including past what a ``Duration`` can hold: the
        // longest.
        assert_eq!(probe_timeout(600.0), longest);
        assert_eq!(probe_timeout(1.9e19), longest);
        assert_eq!(probe_timeout(1e300), longest);
        assert_eq!(probe_timeout(f64::MAX), longest);
        // Not a number at all: the default.
        assert_eq!(probe_timeout(f64::NAN), default);
        assert_eq!(probe_timeout(f64::INFINITY), default);
        assert_eq!(probe_timeout(f64::NEG_INFINITY), default);
    }
}
