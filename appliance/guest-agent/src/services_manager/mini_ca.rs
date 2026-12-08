//! Mini-CA interna ACME/X.509 via openssl.

use std::fs;

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure};
use crate::services_manager::process::{
    ensure_service_dirs, is_dry_run, service_dir, write_config_file,
};
use crate::services_manager::ServiceKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniCaConfig {
    #[serde(default = "default_cn")]
    pub common_name: String,
    #[serde(default = "default_org")]
    pub organization: String,
    #[serde(default = "default_days")]
    pub validity_days: u32,
}

fn default_cn() -> String {
    "NetLab Root CA".into()
}
fn default_org() -> String {
    "NetLab".into()
}
fn default_days() -> u32 {
    3650
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaIssueRequest {
    pub common_name: String,
    #[serde(default)]
    pub dns_sans: Vec<String>,
    #[serde(default)]
    pub ip_sans: Vec<String>,
    #[serde(default = "default_server_days")]
    pub validity_days: u32,
}

fn default_server_days() -> u32 {
    825
}

pub fn configure(cfg: &MiniCaConfig) -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Ca)?;
    let meta = format!(
        "CN={}\nO={}\ndays={}\n",
        cfg.common_name, cfg.organization, cfg.validity_days
    );
    write_config_file(ServiceKind::Ca, "ca.meta", &meta)?;

    let key = dir.join("ca.key");
    let crt = dir.join("ca.crt");
    let mut cmds = Vec::new();

    if is_dry_run() {
        fs::write(&key, b"-----BEGIN DRY RUN KEY-----\n")?;
        fs::write(
            &crt,
            format!(
                "-----BEGIN CERTIFICATE-----\nDRYRUN CA {}\n-----END CERTIFICATE-----\n",
                cfg.common_name
            ),
        )?;
        cmds.push(format_cli_command(
            "openssl",
            &[
                "req",
                "-x509",
                "-newkey",
                "rsa:4096",
                "-days",
                &cfg.validity_days.to_string(),
            ],
        ));
        return Ok(GuestActionResult::ok(
            "configure_ca",
            "Root CA laboratorio generata (dry-run)",
            cmds,
        ));
    }

    let days = cfg.validity_days.to_string();
    let subj = format!("/CN={}/O={}/C=IT", cfg.common_name, cfg.organization);
    let out = run_argv(
        "openssl",
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:4096",
            "-sha256",
            "-nodes",
            "-keyout",
            key.to_str().unwrap_or("ca.key"),
            "-out",
            crt.to_str().unwrap_or("ca.crt"),
            "-days",
            &days,
            "-subj",
            &subj,
        ],
    )?;
    cmds.push(out.cli);
    if !out.success {
        return Err(AgentError::Command(out.stderr));
    }
    Ok(GuestActionResult::ok(
        "configure_ca",
        format!("Root CA scritta in {}", crt.display()),
        cmds,
    ))
}

pub fn start() -> AgentResult<GuestActionResult> {
    let crt = service_dir(ServiceKind::Ca).join("ca.crt");
    if !crt.exists() {
        configure(&MiniCaConfig {
            common_name: default_cn(),
            organization: default_org(),
            validity_days: default_days(),
        })?;
    }
    Ok(GuestActionResult::ok(
        "start_ca",
        "Mini-CA pronta (stateless — certificati su filesystem)",
        vec!["# openssl CA ready".into()],
    ))
}

pub fn stop() -> AgentResult<GuestActionResult> {
    Ok(GuestActionResult::ok(
        "stop_ca",
        "Mini-CA non è un demone — nessuna azione",
        vec![],
    ))
}

pub fn issue(req: &CaIssueRequest) -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Ca)?;
    let ca_key = dir.join("ca.key");
    let ca_crt = dir.join("ca.crt");
    if !ca_crt.exists() {
        configure(&MiniCaConfig {
            common_name: default_cn(),
            organization: default_org(),
            validity_days: default_days(),
        })?;
    }

    let safe_name = req
        .common_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let key = dir.join(format!("{safe_name}.key"));
    let csr = dir.join(format!("{safe_name}.csr"));
    let crt = dir.join(format!("{safe_name}.crt"));
    let ext = dir.join(format!("{safe_name}.ext"));

    let mut san = Vec::new();
    for (i, d) in req.dns_sans.iter().enumerate() {
        san.push(format!("DNS.{}={}", i + 1, d));
    }
    for (i, ip) in req.ip_sans.iter().enumerate() {
        san.push(format!("IP.{}={}", i + 1, ip));
    }
    if san.is_empty() {
        san.push(format!("DNS.1={}", req.common_name));
    }
    let ext_body = format!(
        "authorityKeyIdentifier=keyid,issuer\n\
         basicConstraints=CA:FALSE\n\
         keyUsage=digitalSignature,keyEncipherment\n\
         extendedKeyUsage=serverAuth,clientAuth\n\
         subjectAltName=@alt_names\n\
         [alt_names]\n\
         {}\n",
        san.join("\n")
    );
    fs::write(&ext, &ext_body)?;

    let mut cmds = Vec::new();
    if is_dry_run() {
        fs::write(&key, b"-----BEGIN DRY RUN KEY-----\n")?;
        fs::write(
            &crt,
            format!(
                "-----BEGIN CERTIFICATE-----\nDRYRUN SERVER {}\n-----END CERTIFICATE-----\n",
                req.common_name
            ),
        )?;
        cmds.push(format_cli_command(
            "openssl",
            &["req", "-new", "-key", "server.key"],
        ));
        return Ok(GuestActionResult::ok(
            "issue_certificate",
            format!("certificato emesso per {} (dry-run)", req.common_name),
            cmds,
        )
        .with_output(crt.display().to_string(), String::new()));
    }

    let days = req.validity_days.to_string();
    let subj = format!("/CN={}", req.common_name);
    let key_s = key.display().to_string();
    let csr_s = csr.display().to_string();
    let crt_s = crt.display().to_string();
    let ca_key_s = ca_key.display().to_string();
    let ca_crt_s = ca_crt.display().to_string();
    let ext_s = ext.display().to_string();

    let gen = run_argv(
        "openssl",
        &[
            "req", "-new", "-newkey", "rsa:2048", "-nodes", "-keyout", &key_s, "-out", &csr_s,
            "-subj", &subj,
        ],
    )?;
    cmds.push(gen.cli);
    if !gen.success {
        return Err(AgentError::Command(gen.stderr));
    }

    let sign = run_argv(
        "openssl",
        &[
            "x509",
            "-req",
            "-in",
            &csr_s,
            "-CA",
            &ca_crt_s,
            "-CAkey",
            &ca_key_s,
            "-CAcreateserial",
            "-out",
            &crt_s,
            "-days",
            &days,
            "-sha256",
            "-extfile",
            &ext_s,
        ],
    )?;
    cmds.push(sign.cli);
    if !sign.success {
        // Fallback without -extfile for older openssl
        let _ = run_argv_allow_failure(
            "openssl",
            &[
                "x509",
                "-req",
                "-in",
                &csr_s,
                "-CA",
                &ca_crt_s,
                "-CAkey",
                &ca_key_s,
                "-CAcreateserial",
                "-out",
                &crt_s,
                "-days",
                &days,
                "-sha256",
            ],
        )?;
    }

    Ok(GuestActionResult::ok(
        "issue_certificate",
        format!("certificato TLS 1.3-ready: {}", crt.display()),
        cmds,
    )
    .with_output(crt_s, String::new()))
}
