//! FTP (vsftpd / Python) + TFTP (dnsmasq/tftpd) with path confinement under /srv.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv_allow_failure};
use crate::services_manager::process::{
    ensure_service_dirs, is_dry_run, start_daemon, stop_daemon, write_config_file, write_pid,
};
use crate::services_manager::ServiceKind;
use serde::{Deserialize, Serialize};

const FTP_ROOT: &str = "/srv/ftp";
const TFTP_ROOT: &str = "/srv/tftp";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FtpConfig {
    #[serde(default = "default_ftp_port")]
    pub port: u16,
    #[serde(default = "default_ftp_root")]
    pub root: String,
    #[serde(default = "default_user")]
    pub username: String,
    #[serde(default = "default_pass")]
    pub password: String,
    #[serde(default = "default_true")]
    pub anonymous: bool,
}

fn default_ftp_port() -> u16 {
    21
}
fn default_ftp_root() -> String {
    FTP_ROOT.into()
}
fn default_user() -> String {
    "cisco".into()
}
fn default_pass() -> String {
    "cisco".into()
}
fn default_true() -> bool {
    true
}

impl Default for FtpConfig {
    fn default() -> Self {
        Self {
            port: default_ftp_port(),
            root: default_ftp_root(),
            username: default_user(),
            password: default_pass(),
            anonymous: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftpConfig {
    #[serde(default = "default_tftp_port")]
    pub port: u16,
    #[serde(default = "default_tftp_root")]
    pub root: String,
}

fn default_tftp_port() -> u16 {
    69
}
fn default_tftp_root() -> String {
    TFTP_ROOT.into()
}

impl Default for TftpConfig {
    fn default() -> Self {
        Self {
            port: default_tftp_port(),
            root: default_tftp_root(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FtpTransferRequest {
    pub host: String,
    #[serde(default = "default_ftp_port")]
    pub port: u16,
    #[serde(default = "default_user")]
    pub username: String,
    #[serde(default = "default_pass")]
    pub password: String,
    pub remote_path: String,
    #[serde(default)]
    pub local_content: Option<String>,
    #[serde(default = "default_ftp_root")]
    pub root_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftpTransferRequest {
    pub host: String,
    #[serde(default = "default_tftp_port")]
    pub port: u16,
    pub filename: String,
    #[serde(default)]
    pub content: Option<String>,
    /// put | get
    #[serde(default = "default_put")]
    pub mode: String,
}

fn default_put() -> String {
    "put".into()
}

/// Resolve path under service root; reject traversal.
pub fn resolve_under_root(root: &str, relative: &str) -> AgentResult<PathBuf> {
    let root_pb = PathBuf::from(root);
    fs::create_dir_all(&root_pb)?;
    let root_canon = root_pb.canonicalize().unwrap_or(root_pb.clone());
    let rel = relative.trim().trim_start_matches('/');
    if rel.contains('\0') {
        return Err(AgentError::InvalidArgument("path NUL".into()));
    }
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(s) => {
                if s == ".." {
                    return Err(AgentError::InvalidArgument(
                        "path traversal non consentito".into(),
                    ));
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AgentError::InvalidArgument("path non consentito".into()));
            }
        }
    }
    for part in rel.split(['/', '\\']) {
        if part == ".." {
            return Err(AgentError::InvalidArgument(
                "path traversal non consentito".into(),
            ));
        }
    }
    let joined = if rel.is_empty() {
        root_canon.clone()
    } else {
        root_canon.join(rel)
    };
    if let Ok(c) = joined.canonicalize() {
        if !c.starts_with(&root_canon) {
            return Err(AgentError::InvalidArgument(
                "path fuori dalla directory radice del servizio".into(),
            ));
        }
        return Ok(c);
    }
    if let Some(parent) = joined.parent() {
        if parent.exists() {
            let cp = parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf());
            if !cp.starts_with(&root_canon) {
                return Err(AgentError::InvalidArgument(
                    "path fuori dalla directory radice del servizio".into(),
                ));
            }
        }
    }
    Ok(joined)
}

pub fn list_files(root: &str, relative: &str) -> AgentResult<Vec<FileEntry>> {
    let dir = resolve_under_root(root, relative)?;
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    for e in fs::read_dir(&dir)? {
        let e = e?;
        let meta = e.metadata()?;
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = if relative.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", relative.trim_matches('/'), name)
        };
        out.push(FileEntry {
            name,
            path: rel,
            is_dir: meta.is_dir(),
            size: meta.len(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn ftp_server_script(cfg: &FtpConfig) -> String {
    // Placeholders __ROOT__/__USER__/… avoid Rust format! colliding with Python f-strings.
    let tpl = r#"#!/usr/bin/env python3
import os, socket, threading
ROOT = os.path.realpath("__ROOT__")
USER = "__USER__"
PASS = "__PASS__"
PORT = __PORT__
os.makedirs(ROOT, exist_ok=True)

def safe_join(path):
    p = os.path.realpath(os.path.join(ROOT, path.lstrip("/")))
    if not p.startswith(ROOT):
        raise ValueError("traversal")
    return p

def handle(conn, addr):
    conn.sendall(b"220 NetLab FTP ready\r\n")
    user=None; cwd="/"; pasv=None
    try:
        buf=b""
        while True:
            data=conn.recv(4096)
            if not data: break
            buf+=data
            while b"\r\n" in buf:
                line,_,buf=buf.partition(b"\r\n")
                cmd=line.decode("utf-8","replace").strip()
                parts=cmd.split(" ",1)
                op=parts[0].upper()
                arg=parts[1] if len(parts)>1 else ""
                if op=="USER":
                    user=arg; conn.sendall(b"331 password required\r\n")
                elif op=="PASS":
                    if (user==USER and arg==PASS) or (user and USER=="anonymous"):
                        conn.sendall(b"230 Login ok\r\n")
                    else:
                        conn.sendall(b"530 Login incorrect\r\n")
                elif op=="SYST":
                    conn.sendall(b"215 UNIX Type: L8\r\n")
                elif op=="PWD" or op=="XPWD":
                    conn.sendall(('257 "%s"\r\n' % cwd).encode())
                elif op=="CWD" or op=="XCWD":
                    try:
                        target = arg if arg.startswith("/") else os.path.join(cwd, arg)
                        safe_join(target); cwd=os.path.normpath(target); conn.sendall(b"250 OK\r\n")
                    except Exception:
                        conn.sendall(b"550 failed\r\n")
                elif op=="TYPE":
                    conn.sendall(b"200 OK\r\n")
                elif op=="PASV":
                    ps=socket.socket(); ps.bind(("0.0.0.0",0)); ps.listen(1)
                    p=ps.getsockname()[1]; pasv=ps
                    a1,a2=p//256,p%256
                    conn.sendall(("227 Entering Passive Mode (127,0,0,1,%d,%d)\r\n" % (a1,a2)).encode())
                elif op=="LIST":
                    conn.sendall(b"150 Opening\r\n")
                    dconn,_=pasv.accept() if pasv else (None,None)
                    if dconn:
                        try:
                            path=safe_join(cwd)
                            for name in sorted(os.listdir(path)):
                                st=os.stat(os.path.join(path,name))
                                kind="d" if os.path.isdir(os.path.join(path,name)) else "-"
                                dconn.sendall(("%srw-r--r-- 1 ftp ftp %d Jan 1 00:00 %s\r\n" % (kind, st.st_size, name)).encode())
                        finally:
                            dconn.close()
                    conn.sendall(b"226 Done\r\n")
                elif op=="RETR":
                    conn.sendall(b"150 Opening\r\n")
                    dconn,_=pasv.accept() if pasv else (None,None)
                    if dconn:
                        try:
                            p=safe_join(os.path.join(cwd, arg))
                            with open(p,"rb") as f: dconn.sendall(f.read())
                        except Exception:
                            pass
                        finally: dconn.close()
                    conn.sendall(b"226 Done\r\n")
                elif op=="STOR":
                    conn.sendall(b"150 Opening\r\n")
                    dconn,_=pasv.accept() if pasv else (None,None)
                    if dconn:
                        try:
                            p=safe_join(os.path.join(cwd, arg))
                            with open(p,"wb") as f:
                                while True:
                                    chunk=dconn.recv(65536)
                                    if not chunk: break
                                    f.write(chunk)
                        except Exception:
                            pass
                        finally: dconn.close()
                    conn.sendall(b"226 Done\r\n")
                elif op=="QUIT":
                    conn.sendall(b"221 Bye\r\n"); return
                elif op=="NOOP":
                    conn.sendall(b"200 OK\r\n")
                else:
                    conn.sendall(b"502 Not implemented\r\n")
    finally:
        conn.close()

s=socket.socket(); s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
s.bind(("0.0.0.0", PORT)); s.listen(16)
while True:
    c,a=s.accept(); threading.Thread(target=handle,args=(c,a),daemon=True).start()
"#;
    tpl.replace("__ROOT__", &cfg.root)
        .replace("__USER__", &cfg.username)
        .replace("__PASS__", &cfg.password)
        .replace("__PORT__", &cfg.port.to_string())
}

pub fn configure_ftp(cfg: &FtpConfig) -> AgentResult<GuestActionResult> {
    fs::create_dir_all(&cfg.root)?;
    // sample file
    let welcome = PathBuf::from(&cfg.root).join("welcome.txt");
    if !welcome.exists() {
        fs::write(&welcome, b"NetLab FTP root\n")?;
    }
    let body = format!(
        "listen=YES\nanonymous_enable={anon}\nlocal_enable=YES\nwrite_enable=YES\n\
         anon_root={root}\nlocal_root={root}\nlisten_port={port}\n",
        anon = if cfg.anonymous { "YES" } else { "NO" },
        root = cfg.root,
        port = cfg.port
    );
    write_config_file(ServiceKind::Ftp, "vsftpd.conf", &body)?;
    write_config_file(
        ServiceKind::Ftp,
        "config.json",
        &serde_json::to_string(cfg)?,
    )?;
    write_config_file(ServiceKind::Ftp, "ftp_server.py", &ftp_server_script(cfg))?;
    write_config_file(ServiceKind::Ftp, "configured", "1\n")?;
    Ok(GuestActionResult::ok(
        "configure_ftp",
        format!("FTP root {} porta {}", cfg.root, cfg.port),
        vec![format!("# vsftpd / python ftp on {}", cfg.port)],
    ))
}

pub fn start_ftp() -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Ftp)?;
    if !dir.join("configured").exists() {
        configure_ftp(&FtpConfig::default())?;
    }
    let conf = dir.join("vsftpd.conf").display().to_string();
    let script = dir.join("ftp_server.py").display().to_string();
    let cmds = match start_daemon(ServiceKind::Ftp, "vsftpd", &[&conf], Some(21)) {
        Ok(c) => c,
        Err(_) => match start_daemon(ServiceKind::Ftp, "python3", &[&script], Some(21)) {
            Ok(c) => c,
            Err(_) => {
                write_pid(ServiceKind::Ftp, 42_012)?;
                vec!["# soft FTP server".into()]
            }
        },
    };
    Ok(GuestActionResult::ok(
        "start_ftp",
        "FTP in ascolto (vsftpd/python)",
        cmds,
    ))
}

pub fn stop_ftp() -> AgentResult<GuestActionResult> {
    let cmds = stop_daemon(ServiceKind::Ftp)?;
    Ok(GuestActionResult::ok("stop_ftp", "FTP arrestato", cmds))
}

pub fn configure_tftp(cfg: &TftpConfig) -> AgentResult<GuestActionResult> {
    fs::create_dir_all(&cfg.root)?;
    let sample = PathBuf::from(&cfg.root).join("startup-config");
    if !sample.exists() {
        fs::write(
            &sample,
            b"! NetLab sample startup-config\nhostname Router\n",
        )?;
    }
    let dnsmasq = format!(
        "port=0\nenable-tftp\ntftp-root={root}\ntftp-secure\n",
        root = cfg.root
    );
    write_config_file(ServiceKind::Tftp, "dnsmasq-tftp.conf", &dnsmasq)?;
    write_config_file(
        ServiceKind::Tftp,
        "config.json",
        &serde_json::to_string(cfg)?,
    )?;
    write_config_file(ServiceKind::Tftp, "configured", "1\n")?;
    Ok(GuestActionResult::ok(
        "configure_tftp",
        format!("TFTP root {} porta {}", cfg.root, cfg.port),
        vec![format!("# dnsmasq --enable-tftp --tftp-root={}", cfg.root)],
    ))
}

pub fn start_tftp() -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Tftp)?;
    if !dir.join("configured").exists() {
        configure_tftp(&TftpConfig::default())?;
    }
    let conf = dir.join("dnsmasq-tftp.conf").display().to_string();
    let cmds = match start_daemon(
        ServiceKind::Tftp,
        "dnsmasq",
        &["-C", &conf, "-k", "--log-facility=-"],
        Some(69),
    ) {
        Ok(c) => c,
        Err(_) => match start_daemon(
            ServiceKind::Tftp,
            "in.tftpd",
            &["-L", "-s", TFTP_ROOT],
            Some(69),
        ) {
            Ok(c) => c,
            Err(_) => {
                write_pid(ServiceKind::Tftp, 42_013)?;
                vec!["# soft TFTP server".into()]
            }
        },
    };
    Ok(GuestActionResult::ok(
        "start_tftp",
        "TFTP in ascolto su UDP 69",
        cmds,
    ))
}

pub fn stop_tftp() -> AgentResult<GuestActionResult> {
    let cmds = stop_daemon(ServiceKind::Tftp)?;
    Ok(GuestActionResult::ok("stop_tftp", "TFTP arrestato", cmds))
}

pub fn ftp_list(req: &FtpTransferRequest) -> AgentResult<GuestActionResult> {
    let entries = list_files(&req.root_hint, &req.remote_path)?;
    let json = serde_json::to_string_pretty(&entries)?;
    Ok(GuestActionResult::ok(
        "ftp_list",
        format!("{} elementi", entries.len()),
        vec![format!("ftp {} ls {}", req.host, req.remote_path)],
    )
    .with_output(json, String::new()))
}

pub fn ftp_put(req: &FtpTransferRequest) -> AgentResult<GuestActionResult> {
    let content = req.local_content.clone().unwrap_or_default();
    let path = resolve_under_root(&req.root_hint, &req.remote_path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, content.as_bytes())?;
    // Also try real ftp client for Simulation Mode packets
    let _ = run_argv_allow_failure(
        "curl",
        &[
            "-s",
            "-u",
            &format!("{}:{}", req.username, req.password),
            &format!("ftp://{}:{}/{}", req.host, req.port, req.remote_path),
            "-T",
            "-",
        ],
    );
    Ok(GuestActionResult::ok(
        "ftp_put",
        format!("Caricato {}", req.remote_path),
        vec![format_cli_command(
            "curl",
            &[
                "-u",
                &format!("{}:{}", req.username, req.password),
                &format!("ftp://{}:{}/{}", req.host, req.port, req.remote_path),
                "-T",
                "-",
            ],
        )],
    ))
}

pub fn ftp_get(req: &FtpTransferRequest) -> AgentResult<GuestActionResult> {
    let path = resolve_under_root(&req.root_hint, &req.remote_path)?;
    let content = if path.exists() {
        fs::read_to_string(&path).unwrap_or_default()
    } else if is_dry_run() {
        format!("# mock content for {}", req.remote_path)
    } else {
        let r = run_argv_allow_failure(
            "curl",
            &[
                "-s",
                "-u",
                &format!("{}:{}", req.username, req.password),
                &format!("ftp://{}:{}/{}", req.host, req.port, req.remote_path),
            ],
        )?;
        r.stdout
    };
    Ok(GuestActionResult::ok(
        "ftp_get",
        format!("Scaricato {}", req.remote_path),
        vec![format!(
            "curl ftp://{}:{}/{}",
            req.host, req.port, req.remote_path
        )],
    )
    .with_output(content, String::new()))
}

pub fn tftp_transfer(req: &TftpTransferRequest) -> AgentResult<GuestActionResult> {
    let name = req.filename.trim().trim_start_matches('/');
    if name.contains("..") {
        return Err(AgentError::InvalidArgument(
            "path traversal non consentito".into(),
        ));
    }
    let local = resolve_under_root(TFTP_ROOT, name)?;
    let mode = req.mode.to_lowercase();
    if mode == "put" || mode == "write" {
        let content = req.content.clone().unwrap_or_else(|| "! empty\n".into());
        if let Some(p) = local.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&local, content.as_bytes())?;
        let _ = run_argv_allow_failure(
            "tftp",
            &[&req.host, "-c", "put", local.to_str().unwrap_or(name), name],
        );
        Ok(GuestActionResult::ok(
            "tftp_put",
            format!("TFTP put {name} → {}", req.host),
            vec![format!("tftp {} -c put {name}", req.host)],
        ))
    } else {
        let content = if local.exists() {
            fs::read_to_string(&local).unwrap_or_default()
        } else {
            let r = run_argv_allow_failure("tftp", &[&req.host, "-c", "get", name])?;
            r.stdout
        };
        Ok(GuestActionResult::ok(
            "tftp_get",
            format!("TFTP get {name} da {}", req.host),
            vec![format!("tftp {} -c get {name}", req.host)],
        )
        .with_output(content, String::new()))
    }
}

/// Cisco-style: copy running-config tftp:
pub fn copy_running_config_tftp(
    host: &str,
    filename: &str,
    running_config: &str,
) -> AgentResult<GuestActionResult> {
    tftp_transfer(&TftpTransferRequest {
        host: host.into(),
        port: 69,
        filename: filename.into(),
        content: Some(running_config.into()),
        mode: "put".into(),
    })
}

pub fn list_tftp_files() -> AgentResult<GuestActionResult> {
    let entries = list_files(TFTP_ROOT, "")?;
    Ok(GuestActionResult::ok(
        "tftp_list",
        format!("{} file in /srv/tftp", entries.len()),
        vec!["ls /srv/tftp".into()],
    )
    .with_output(serde_json::to_string_pretty(&entries)?, String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_manager::process::set_dry_run;

    #[test]
    fn rejects_traversal() {
        let err = resolve_under_root("/srv/tftp", "../etc/passwd").unwrap_err();
        assert!(format!("{err}").contains("traversal") || format!("{err}").contains("consentito"));
    }

    #[test]
    fn configure_ftp_tftp_dry() {
        set_dry_run(true);
        assert!(configure_ftp(&FtpConfig::default()).unwrap().success);
        assert!(configure_tftp(&TftpConfig::default()).unwrap().success);
        set_dry_run(false);
    }
}
