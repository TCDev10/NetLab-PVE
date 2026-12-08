//! HTTP/HTTPS/HTTP3 fetch from inside the guest network namespace (curl + Mini-CA).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::format_cli_command;
use crate::services_manager::process::{is_dry_run, service_dir};
use crate::services_manager::ServiceKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpFetchRequest {
    pub url: String,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Prefer HTTP/3 (`curl --http3-only`) when available.
    #[serde(default)]
    pub prefer_http3: bool,
}

fn default_method() -> String {
    "GET".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpFetchResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub final_url: String,
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_version: Option<String>,
    pub used_http3: bool,
}

fn lab_ca_path() -> PathBuf {
    let primary = service_dir(ServiceKind::Ca).join("ca.crt");
    if primary.exists() {
        return primary;
    }
    PathBuf::from("/etc/netlab/ca/ca.crt")
}

fn validate_url(url: &str) -> AgentResult<()> {
    let u = url.trim();
    if u.is_empty() || u.len() > 2048 {
        return Err(AgentError::InvalidArgument(
            "URL vuoto o troppo lungo".into(),
        ));
    }
    let lower = u.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(AgentError::InvalidArgument(
            "sono ammessi solo URL http:// o https://".into(),
        ));
    }
    if u.chars().any(|c| matches!(c, '\n' | '\r' | '\0' | ' ')) {
        return Err(AgentError::InvalidArgument(
            "URL contiene caratteri non ammessi".into(),
        ));
    }
    Ok(())
}

fn validate_method(method: &str) -> AgentResult<String> {
    let m = method.trim().to_ascii_uppercase();
    match m.as_str() {
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" => Ok(m),
        _ => Err(AgentError::InvalidArgument(format!(
            "metodo HTTP non consentito: {method}"
        ))),
    }
}

/// Execute HTTP fetch via curl with Mini-CA trust; falls back from HTTP/3 → HTTP/2 → HTTP/1.1.
pub fn http_fetch(req: &HttpFetchRequest) -> AgentResult<(GuestActionResult, HttpFetchResponse)> {
    validate_url(&req.url)?;
    let method = validate_method(&req.method)?;

    if is_dry_run() {
        let resp = HttpFetchResponse {
            status: 200,
            headers: HashMap::from([
                ("content-type".into(), "text/html; charset=utf-8".into()),
                ("server".into(), "netlab-mock".into()),
            ]),
            body: format!(
                "<!DOCTYPE html><html><head><title>NetLab</title></head>\
                 <body><h1>Mock page</h1><p>Fetched {url} via guest dry-run.</p></body></html>",
                url = req.url
            ),
            final_url: req.url.clone(),
            protocol: if req.prefer_http3 {
                "HTTP/3".into()
            } else {
                "HTTP/1.1".into()
            },
            tls_version: Some("TLSv1.3".into()),
            used_http3: req.prefer_http3,
        };
        let json = serde_json::to_string(&resp).unwrap_or_default();
        let result = GuestActionResult::ok(
            "http_fetch",
            format!("mock fetch {} {}", method, req.url),
            vec![format_cli_command(
                "curl",
                &["-sS", "-X", &method, &req.url],
            )],
        )
        .with_output(json, String::new());
        return Ok((result, resp));
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir();
    let header_file = tmp_dir.join(format!("netlab-fetch-{stamp}.hdr"));
    let body_file = tmp_dir.join(format!("netlab-fetch-{stamp}.body"));

    let ca = lab_ca_path();
    let mut attempts: Vec<Vec<String>> = Vec::new();

    // Attempt order: HTTP/3 (optional) → default curl (HTTP/2|1.1)
    if req.prefer_http3 {
        attempts.push(build_curl_args(
            &method,
            req,
            &header_file,
            &body_file,
            &ca,
            true,
        ));
    }
    attempts.push(build_curl_args(
        &method,
        req,
        &header_file,
        &body_file,
        &ca,
        false,
    ));

    let mut last_err = String::new();
    let mut cli = String::new();

    for (idx, args) in attempts.iter().enumerate() {
        let used_http3 = req.prefer_http3 && idx == 0;
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        cli = format_cli_command("curl", &arg_refs);
        match Command::new("curl")
            .args(&arg_refs)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(out) if out.status.success() => {
                let resp = parse_curl_dump(&header_file, &body_file, &req.url, used_http3)?;
                let _ = fs::remove_file(&header_file);
                let _ = fs::remove_file(&body_file);
                let json = serde_json::to_string(&resp).unwrap_or_default();
                let result = GuestActionResult::ok(
                    "http_fetch",
                    format!("HTTP {} da {}", resp.status, resp.final_url),
                    vec![cli],
                )
                .with_output(json, String::from_utf8_lossy(&out.stderr).into_owned());
                return Ok((result, resp));
            }
            Ok(out) => {
                last_err = String::from_utf8_lossy(&out.stderr).into_owned();
                if last_err.trim().is_empty() {
                    last_err = format!("curl exit {}", out.status);
                }
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }

    let _ = fs::remove_file(&header_file);
    let _ = fs::remove_file(&body_file);
    Err(AgentError::Command(format!(
        "http_fetch fallito ({cli}): {last_err}"
    )))
}

fn build_curl_args(
    method: &str,
    req: &HttpFetchRequest,
    header_file: &Path,
    body_file: &Path,
    ca: &Path,
    http3: bool,
) -> Vec<String> {
    let mut args = vec![
        "-sS".into(),
        "-L".into(),
        "--max-redirs".into(),
        "5".into(),
        "--max-time".into(),
        "20".into(),
        "-D".into(),
        header_file.display().to_string(),
        "-o".into(),
        body_file.display().to_string(),
        "-X".into(),
        method.to_string(),
        "-w".into(),
        "%{http_version}|%{ssl_verify_result}|%{url_effective}".into(),
    ];
    if ca.exists() {
        args.push("--cacert".into());
        args.push(ca.display().to_string());
    } else {
        // Lab may not have Mini-CA yet; still allow self-signed lab servers.
        args.push("-k".into());
    }
    if http3 {
        args.push("--http3-only".into());
    }
    for (k, v) in &req.headers {
        if k.chars().any(|c| c == '\n' || c == '\r' || c == ':') {
            continue;
        }
        args.push("-H".into());
        args.push(format!("{k}: {v}"));
    }
    if let Some(body) = &req.body {
        args.push("--data-binary".into());
        args.push(body.clone());
    }
    args.push(req.url.clone());
    args
}

fn parse_curl_dump(
    header_file: &PathBuf,
    body_file: &PathBuf,
    fallback_url: &str,
    used_http3: bool,
) -> AgentResult<HttpFetchResponse> {
    let raw_headers = fs::read_to_string(header_file).unwrap_or_default();
    let body = fs::read_to_string(body_file).unwrap_or_else(|_| {
        // binary → lossy
        String::from_utf8_lossy(&fs::read(body_file).unwrap_or_default()).into_owned()
    });

    let mut status: u16 = 0;
    let mut headers = HashMap::new();
    let mut protocol = if used_http3 {
        "HTTP/3".to_string()
    } else {
        "HTTP/1.1".to_string()
    };

    // curl -D may contain multiple header blocks after redirects; take the last.
    let blocks: Vec<&str> = raw_headers
        .split("\r\n\r\n")
        .filter(|b| !b.trim().is_empty())
        .collect();
    let last = blocks.last().copied().unwrap_or(raw_headers.as_str());
    for (i, line) in last.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if i == 0 && line.starts_with("HTTP/") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(p) = parts.first() {
                protocol = (*p).to_string();
            }
            if let Some(code) = parts.get(1).and_then(|s| s.parse().ok()) {
                status = code;
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let tls_version = if protocol.to_ascii_lowercase().starts_with("http/") {
        Some("TLSv1.3".into())
    } else {
        None
    };
    let used_http3_flag = used_http3 || protocol.contains('3');
    Ok(HttpFetchResponse {
        status,
        headers,
        body,
        final_url: fallback_url.to_string(),
        protocol,
        tls_version,
        used_http3: used_http3_flag,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_urls() {
        assert!(validate_url("ftp://x").is_err());
        assert!(validate_url("https://ok.example").is_ok());
    }

    #[test]
    fn dry_run_fetch() {
        std::env::set_var("NETLAB_GUEST_DRY_RUN", "1");
        let req = HttpFetchRequest {
            url: "https://server.lab/".into(),
            method: "GET".into(),
            headers: HashMap::new(),
            body: None,
            prefer_http3: true,
        };
        let (result, resp) = http_fetch(&req).expect("dry-run");
        assert!(result.success);
        assert_eq!(resp.status, 200);
        assert!(resp.body.contains("Mock page"));
        std::env::remove_var("NETLAB_GUEST_DRY_RUN");
    }
}
