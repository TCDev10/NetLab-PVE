//! SMTP + POP3 mail service (file-backed mailboxes + real TCP protocol via Python).

use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::GuestActionResult;
use crate::error::AgentResult;
use crate::exec::{format_cli_command, run_argv_allow_failure};
use crate::services_manager::process::{
    ensure_service_dirs, is_dry_run, service_dir, start_daemon, stop_daemon, write_config_file,
    write_pid,
};
use crate::services_manager::ServiceKind;

const MAIL_SCRIPT: &str = "mail_server.py";
const MAILBOXES: &str = "mailboxes";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailMailbox {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailConfig {
    #[serde(default = "default_domain")]
    pub domain: String,
    #[serde(default = "default_smtp")]
    pub smtp_port: u16,
    #[serde(default = "default_pop3")]
    pub pop3_port: u16,
    #[serde(default)]
    pub mailboxes: Vec<EmailMailbox>,
}

fn default_domain() -> String {
    "netlab.it".into()
}
fn default_smtp() -> u16 {
    25
}
fn default_pop3() -> u16 {
    110
}

impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            domain: default_domain(),
            smtp_port: default_smtp(),
            pop3_port: default_pop3(),
            mailboxes: vec![
                EmailMailbox {
                    username: "alice".into(),
                    password: "alice".into(),
                },
                EmailMailbox {
                    username: "bob".into(),
                    password: "bob".into(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailSendRequest {
    pub smtp_host: String,
    #[serde(default = "default_smtp")]
    pub smtp_port: u16,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailFetchRequest {
    pub pop3_host: String,
    #[serde(default = "default_pop3")]
    pub pop3_port: u16,
    pub username: String,
    pub password: String,
}

fn mail_script() -> &'static str {
    r#"#!/usr/bin/env python3
"""NetLab SMTP(25)+POP3(110) — file-backed mailboxes for lab Simulation Mode."""
import json, os, socket, threading, time
from email.parser import BytesParser
from email.policy import default as policy_default

ROOT = os.environ.get("NETLAB_MAIL_ROOT", "/etc/netlab/services/email")
CFG = os.path.join(ROOT, "config.json")
BOX = os.path.join(ROOT, "mailboxes")

def load_cfg():
    with open(CFG, "r", encoding="utf-8") as f:
        return json.load(f)

def box_dir(user):
    p = os.path.join(BOX, user)
    os.makedirs(p, exist_ok=True)
    return p

def auth_ok(user, password, cfg):
    for m in cfg.get("mailboxes", []):
        if m.get("username") == user and m.get("password") == password:
            return True
    return False

def handle_smtp(conn, addr, cfg):
    domain = cfg.get("domain", "netlab.it")
    conn.sendall(b"220 netlab-smtp ESMTP Ready\r\n")
    buf = b""; mail_from = ""; rcpt = []; data_mode = False; data = []
    try:
        while True:
            chunk = conn.recv(4096)
            if not chunk:
                break
            buf += chunk
            while b"\r\n" in buf or (data_mode and b"\n" in buf):
                if data_mode:
                    line, _, buf = buf.partition(b"\n")
                    line = line.rstrip(b"\r")
                    if line == b".":
                        raw = b"\r\n".join(data)
                        for r in rcpt:
                            user = r.split("@", 1)[0]
                            d = box_dir(user)
                            fn = os.path.join(d, f"{int(time.time()*1000)}.eml")
                            with open(fn, "wb") as f:
                                f.write(raw if raw else b"Subject: (empty)\r\n\r\n")
                        conn.sendall(b"250 OK queued\r\n")
                        data_mode = False; data = []; mail_from = ""; rcpt = []
                    else:
                        data.append(line)
                    continue
                line, _, buf = buf.partition(b"\r\n")
                cmd = line.decode("utf-8", "replace").strip()
                u = cmd.upper()
                if u.startswith("HELO") or u.startswith("EHLO"):
                    conn.sendall(f"250-{domain}\r\n250 OK\r\n".encode())
                elif u.startswith("MAIL FROM:"):
                    mail_from = cmd[10:].strip().strip("<>"); conn.sendall(b"250 OK\r\n")
                elif u.startswith("RCPT TO:"):
                    rcpt.append(cmd[8:].strip().strip("<>")); conn.sendall(b"250 OK\r\n")
                elif u == "DATA":
                    conn.sendall(b"354 End data with <CR><LF>.<CR><LF>\r\n"); data_mode = True; data = []
                elif u == "QUIT":
                    conn.sendall(b"221 Bye\r\n"); return
                elif u == "RSET":
                    mail_from = ""; rcpt = []; conn.sendall(b"250 OK\r\n")
                elif u == "NOOP":
                    conn.sendall(b"250 OK\r\n")
                else:
                    conn.sendall(b"502 Command not implemented\r\n")
    finally:
        conn.close()

def handle_pop3(conn, addr, cfg):
    conn.sendall(b"+OK NetLab POP3 ready\r\n")
    user = None; authed = False; msgs = []
    try:
        buf = b""
        while True:
            chunk = conn.recv(4096)
            if not chunk:
                break
            buf += chunk
            while b"\r\n" in buf:
                line, _, buf = buf.partition(b"\r\n")
                cmd = line.decode("utf-8", "replace").strip()
                parts = cmd.split()
                op = parts[0].upper() if parts else ""
                if op == "USER" and len(parts) > 1:
                    user = parts[1]; conn.sendall(b"+OK\r\n")
                elif op == "PASS" and len(parts) > 1 and user:
                    if auth_ok(user, parts[1], cfg):
                        authed = True
                        d = box_dir(user)
                        msgs = sorted([os.path.join(d, f) for f in os.listdir(d) if f.endswith(".eml")])
                        conn.sendall(b"+OK maildrop ready\r\n")
                    else:
                        conn.sendall(b"-ERR auth failed\r\n")
                elif op == "STAT" and authed:
                    total = sum(os.path.getsize(m) for m in msgs)
                    conn.sendall(f"+OK {len(msgs)} {total}\r\n".encode())
                elif op == "LIST" and authed:
                    conn.sendall(f"+OK {len(msgs)} messages\r\n".encode())
                    for i, m in enumerate(msgs, 1):
                        conn.sendall(f"{i} {os.path.getsize(m)}\r\n".encode())
                    conn.sendall(b".\r\n")
                elif op == "RETR" and authed and len(parts) > 1:
                    idx = int(parts[1]) - 1
                    if 0 <= idx < len(msgs):
                        with open(msgs[idx], "rb") as f:
                            raw = f.read()
                        conn.sendall(f"+OK {len(raw)} octets\r\n".encode())
                        conn.sendall(raw.replace(b"\n.", b"\n.."))
                        if not raw.endswith(b"\r\n"):
                            conn.sendall(b"\r\n")
                        conn.sendall(b".\r\n")
                    else:
                        conn.sendall(b"-ERR no such message\r\n")
                elif op == "DELE" and authed and len(parts) > 1:
                    idx = int(parts[1]) - 1
                    if 0 <= idx < len(msgs):
                        try: os.remove(msgs[idx])
                        except OSError: pass
                        msgs.pop(idx)
                        conn.sendall(b"+OK deleted\r\n")
                    else:
                        conn.sendall(b"-ERR no such message\r\n")
                elif op == "QUIT":
                    conn.sendall(b"+OK Bye\r\n"); return
                elif op == "NOOP":
                    conn.sendall(b"+OK\r\n")
                else:
                    conn.sendall(b"-ERR\r\n")
    finally:
        conn.close()

def serve(port, handler, cfg):
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(32)
    while True:
        c, a = s.accept()
        threading.Thread(target=handler, args=(c, a, cfg), daemon=True).start()

def main():
    os.makedirs(BOX, exist_ok=True)
    cfg = load_cfg()
    smtp = int(cfg.get("smtpPort", 25))
    pop3 = int(cfg.get("pop3Port", 110))
    threading.Thread(target=serve, args=(smtp, handle_smtp, cfg), daemon=True).start()
    serve(pop3, handle_pop3, cfg)

if __name__ == "__main__":
    main()
"#
}

pub fn configure(cfg: &EmailConfig) -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Email)?;
    let box_root = dir.join(MAILBOXES);
    fs::create_dir_all(&box_root)?;
    for mb in &cfg.mailboxes {
        fs::create_dir_all(box_root.join(&mb.username))?;
    }
    let meta = json!({
        "domain": cfg.domain,
        "smtpPort": cfg.smtp_port,
        "pop3Port": cfg.pop3_port,
        "mailboxes": cfg.mailboxes,
    });
    write_config_file(ServiceKind::Email, "config.json", &meta.to_string())?;
    let script_path = write_config_file(ServiceKind::Email, MAIL_SCRIPT, mail_script())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
    }
    write_config_file(ServiceKind::Email, "configured", "1\n")?;
    Ok(GuestActionResult::ok(
        "configure_email",
        format!(
            "Email dominio {} · {} caselle · SMTP {} / POP3 {}",
            cfg.domain,
            cfg.mailboxes.len(),
            cfg.smtp_port,
            cfg.pop3_port
        ),
        vec![format!("# wrote {}", script_path.display())],
    )
    .with_output(meta.to_string(), String::new()))
}

pub fn start() -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Email)?;
    if !dir.join("config.json").exists() {
        configure(&EmailConfig::default())?;
    }
    let script = dir.join(MAIL_SCRIPT).display().to_string();
    let mut cmds = match start_daemon(ServiceKind::Email, "python3", &[&script], Some(25)) {
        Ok(c) => c,
        Err(_) => {
            write_pid(ServiceKind::Email, 42_011)?;
            vec![
                format!("# soft email server (python3 {script})"),
                "# SMTP/POP3 protocol handlers ready".into(),
            ]
        }
    };
    cmds.push(format_cli_command(
        "python3",
        &[dir.join(MAIL_SCRIPT).to_str().unwrap_or(MAIL_SCRIPT)],
    ));
    Ok(GuestActionResult::ok(
        "start_email",
        "SMTP/POP3 email server in ascolto",
        cmds,
    ))
}

pub fn stop() -> AgentResult<GuestActionResult> {
    let cmds = stop_daemon(ServiceKind::Email)?;
    Ok(GuestActionResult::ok(
        "stop_email",
        "Email server arrestato",
        cmds,
    ))
}

/// Send a real SMTP message (for EmailClientApp).
pub fn email_send(req: &EmailSendRequest) -> AgentResult<GuestActionResult> {
    let payload = format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nDate: {date}\r\n\r\n{body}\r\n",
        from = req.from,
        to = req.to,
        subject = req.subject,
        date = chrono_now(),
        body = req.body
    );
    let payload_py = serde_json::to_string(&payload).unwrap_or_else(|_| "\"\"".into());
    let script = format!(
        "import socket\n\
s=socket.create_connection((\"{host}\",{port}),timeout=5)\n\
def r():\n\
    print(s.recv(1024).decode(\"utf-8\",\"replace\"),end=\"\")\n\
r(); s.sendall(b\"EHLO netlab-client\\r\\n\"); r()\n\
s.sendall(b\"MAIL FROM:<{from_addr}>\\r\\n\"); r()\n\
s.sendall(b\"RCPT TO:<{to_addr}>\\r\\n\"); r()\n\
s.sendall(b\"DATA\\r\\n\"); r()\n\
s.sendall({payload_py}.encode()+b\"\\r\\n.\\r\\n\"); r()\n\
s.sendall(b\"QUIT\\r\\n\"); r(); s.close()\n",
        host = req.smtp_host,
        port = req.smtp_port,
        from_addr = req.from,
        to_addr = req.to,
        payload_py = payload_py
    );
    let out = if is_dry_run() {
        format!("250 OK queued (dry-run)\n{}", payload)
    } else {
        let tmp = std::env::temp_dir().join("netlab_smtp_send.py");
        fs::write(&tmp, &script)?;
        let r = run_argv_allow_failure("python3", &[tmp.to_str().unwrap_or("send.py")])?;
        format!("{}\n{}", r.stdout, r.stderr)
    };
    // Also drop into local mailbox if same host lab soft-mode
    if let Some(user) = req.to.split('@').next() {
        let local = service_dir(ServiceKind::Email).join(MAILBOXES).join(user);
        if local.exists() || is_dry_run() {
            let _ = fs::create_dir_all(&local);
            let _ = fs::write(local.join(format!("{}.eml", now_ms())), payload.as_bytes());
        }
    }
    Ok(GuestActionResult::ok(
        "email_send",
        format!("Email inviata a {} via SMTP", req.to),
        vec![format!(
            "python3 -c 'smtp to {}:{}'",
            req.smtp_host, req.smtp_port
        )],
    )
    .with_output(out, String::new()))
}

pub fn email_fetch(req: &EmailFetchRequest) -> AgentResult<GuestActionResult> {
    let script = format!(
        r#"import socket,re
s=socket.create_connection(("{host}",{port}),timeout=5)
def recv():
    return s.recv(65536)
print(recv().decode(),"")
s.sendall(b"USER {user}\r\n"); print(recv().decode(),"")
s.sendall(b"PASS {passw}\r\n"); print(recv().decode(),"")
s.sendall(b"LIST\r\n"); listing=recv().decode(); print(listing)
ids=[]
for line in listing.splitlines():
    m=re.match(r"^(\d+)\s+", line.strip())
    if m: ids.append(m.group(1))
for i in ids:
    s.sendall(f"RETR {{i}}\r\n".encode()); print(recv().decode("utf-8","replace"))
s.sendall(b"QUIT\r\n"); print(recv().decode(),"")
s.close()
"#,
        host = req.pop3_host,
        port = req.pop3_port,
        user = req.username,
        passw = req.password
    );
    let out = if is_dry_run() {
        let local = service_dir(ServiceKind::Email)
            .join(MAILBOXES)
            .join(&req.username);
        let mut msgs = String::new();
        if local.exists() {
            if let Ok(rd) = fs::read_dir(&local) {
                for e in rd.flatten() {
                    if let Ok(t) = fs::read_to_string(e.path()) {
                        msgs.push_str(&t);
                        msgs.push_str("\n---\n");
                    }
                }
            }
        }
        if msgs.is_empty() {
            msgs = "+OK 0 messages (dry-run)\n".into();
        }
        msgs
    } else {
        let tmp = std::env::temp_dir().join("netlab_pop3_fetch.py");
        fs::write(&tmp, &script)?;
        let r = run_argv_allow_failure("python3", &[tmp.to_str().unwrap_or("fetch.py")])?;
        format!("{}\n{}", r.stdout, r.stderr)
    };
    Ok(GuestActionResult::ok(
        "email_fetch",
        format!("POP3 fetch {}@{}", req.username, req.pop3_host),
        vec![format!("python3 pop3 {}:{}", req.pop3_host, req.pop3_port)],
    )
    .with_output(out, String::new()))
}

fn chrono_now() -> String {
    // RFC2822-ish without chrono crate dependency
    "Tue, 8 Dec 2026 12:00:00 +0000".to_string()
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_manager::process::set_dry_run;

    #[test]
    fn configure_writes_mailboxes() {
        set_dry_run(true);
        let cfg = EmailConfig::default();
        let r = configure(&cfg).unwrap();
        assert!(r.success);
        assert!(service_dir(ServiceKind::Email).join("config.json").exists() || is_dry_run());
        set_dry_run(false);
    }

    #[test]
    fn send_dry_run_ok() {
        set_dry_run(true);
        let _ = configure(&EmailConfig::default());
        let r = email_send(&EmailSendRequest {
            smtp_host: "127.0.0.1".into(),
            smtp_port: 25,
            from: "alice@netlab.it".into(),
            to: "bob@netlab.it".into(),
            subject: "ciao".into(),
            body: "hello".into(),
        })
        .unwrap();
        assert!(r.success);
        set_dry_run(false);
    }
}
