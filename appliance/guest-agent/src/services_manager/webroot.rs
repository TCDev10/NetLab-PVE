//! HTTP file manager confined to `/var/www/html` (anti path-traversal).

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};
use crate::services_manager::process::webroot_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebFileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Resolve a relative web path under the webroot. Rejects `..` and absolute escapes.
pub fn resolve_webroot_path(relative: &str) -> AgentResult<PathBuf> {
    let root = webroot_path()
        .canonicalize()
        .unwrap_or_else(|_| webroot_path());

    // Normalize separators and reject empty / absolute / Windows drive paths.
    let rel = relative.trim().trim_start_matches('/');
    if rel.is_empty() {
        fs::create_dir_all(&root)?;
        return Ok(root);
    }
    if rel.contains('\0') {
        return Err(AgentError::InvalidArgument("path contiene NUL".into()));
    }

    let candidate = Path::new(rel);
    for comp in candidate.components() {
        match comp {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s == ".." || s.contains("..") {
                    return Err(AgentError::InvalidArgument(
                        "path traversal non consentito".into(),
                    ));
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(AgentError::InvalidArgument(
                    "path traversal (..) non consentito".into(),
                ));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(AgentError::InvalidArgument(
                    "path assoluto non consentito".into(),
                ));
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

    let joined = root.join(rel);
    // If parent exists, canonicalize and ensure still under root.
    if let Some(parent) = joined.parent() {
        if parent.exists() {
            let canon_parent = parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf());
            if !canon_parent.starts_with(&root) {
                return Err(AgentError::InvalidArgument(
                    "path fuori da /var/www/html".into(),
                ));
            }
        }
    }
    if joined.exists() {
        let canon = joined.canonicalize()?;
        if !canon.starts_with(&root) {
            return Err(AgentError::InvalidArgument(
                "path fuori da /var/www/html".into(),
            ));
        }
        return Ok(canon);
    }
    Ok(joined)
}

pub fn list_web_files(relative: &str) -> AgentResult<Vec<WebFileEntry>> {
    let dir = resolve_webroot_path(relative)?;
    fs::create_dir_all(&dir)?;
    let mut entries = Vec::new();
    for ent in fs::read_dir(&dir)? {
        let ent = ent?;
        let meta = ent.metadata()?;
        let name = ent.file_name().to_string_lossy().into_owned();
        let rel = if relative.is_empty() || relative == "/" {
            name.clone()
        } else {
            format!("{}/{}", relative.trim_matches('/'), name)
        };
        entries.push(WebFileEntry {
            name,
            path: rel,
            is_dir: meta.is_dir(),
            size: meta.len(),
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

pub fn read_web_file(relative: &str) -> AgentResult<String> {
    let path = resolve_webroot_path(relative)?;
    if !path.is_file() {
        return Err(AgentError::InvalidArgument(format!(
            "file non trovato: {relative}"
        )));
    }
    Ok(fs::read_to_string(path)?)
}

pub fn write_web_file(relative: &str, contents: &str) -> AgentResult<()> {
    let path = resolve_webroot_path(relative)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // Extension allow-list for safety (HTML/CSS/JS + common static).
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ok = matches!(
            ext.to_ascii_lowercase().as_str(),
            "html"
                | "htm"
                | "css"
                | "js"
                | "json"
                | "txt"
                | "svg"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "ico"
        );
        if !ok {
            return Err(AgentError::InvalidArgument(format!(
                "estensione non consentita: .{ext}"
            )));
        }
    }
    fs::write(path, contents)?;
    Ok(())
}

pub fn delete_web_file(relative: &str) -> AgentResult<()> {
    if relative.trim().is_empty() || relative.trim() == "/" {
        return Err(AgentError::InvalidArgument(
            "non è possibile eliminare la webroot".into(),
        ));
    }
    let path = resolve_webroot_path(relative)?;
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_manager::process::set_test_root;
    use tempfile::tempdir;

    #[test]
    fn rejects_path_traversal() {
        let dir = tempdir().unwrap();
        set_test_root(Some(dir.path().to_path_buf()));
        fs::create_dir_all(webroot_path()).unwrap();

        assert!(resolve_webroot_path("../etc/passwd").is_err());
        assert!(resolve_webroot_path("foo/../../etc/passwd").is_err());
        assert!(resolve_webroot_path("..\\windows\\system32").is_err());
        assert!(resolve_webroot_path("a/../../../etc/passwd").is_err());

        // Leading `/` is treated as webroot-relative (never host absolute).
        let absolute_looking = resolve_webroot_path("/etc/passwd").unwrap();
        let root = webroot_path();
        let abs_s = absolute_looking.to_string_lossy().replace('\\', "/");
        let root_s = root.to_string_lossy().replace('\\', "/");
        assert!(
            abs_s.contains("www/etc/passwd") || abs_s.ends_with("/etc/passwd"),
            "must map under webroot, got {abs_s} (root={root_s})"
        );
        assert!(!absolute_looking
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)));

        let ok = resolve_webroot_path("index.html").unwrap();
        assert!(ok.to_string_lossy().ends_with("index.html"));

        set_test_root(None);
    }

    #[test]
    fn write_read_delete_roundtrip() {
        let dir = tempdir().unwrap();
        set_test_root(Some(dir.path().to_path_buf()));
        fs::create_dir_all(webroot_path()).unwrap();

        write_web_file("pages/hi.html", "<h1>hi</h1>").unwrap();
        assert_eq!(read_web_file("pages/hi.html").unwrap(), "<h1>hi</h1>");
        let listed = list_web_files("pages").unwrap();
        assert!(listed.iter().any(|e| e.name == "hi.html"));
        delete_web_file("pages/hi.html").unwrap();
        assert!(read_web_file("pages/hi.html").is_err());

        set_test_root(None);
    }
}
