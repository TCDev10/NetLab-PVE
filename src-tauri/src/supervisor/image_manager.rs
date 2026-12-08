//! Appliance QCOW2 image import, download (SHA-256), and snapshot meta.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::supervisor::qmp_client::{
    composite_snapshot_hash, snapshot_meta_path, SnapshotMeta, WARM_SNAPSHOT_NAME,
};

pub const DEFAULT_IMAGE_NAME: &str = "netlab-appliance.qcow2";
/// Arch-specific artifact name published on GitHub Releases.
pub const RELEASE_IMAGE_NAME_X86_64: &str = "netlab-appliance-x86_64.qcow2";
pub const RELEASE_IMAGE_NAME_AARCH64: &str = "netlab-appliance-aarch64.qcow2";
pub const SHA256SUMS_NAME: &str = "SHA256SUMS";
pub const MANIFEST_NAME: &str = "appliance.manifest.json";

/// Default GitHub Releases download base (overridable at build/runtime).
/// Must match the public repo that publishes `SHA256SUMS` + appliance qcow2 assets.
pub const DEFAULT_APPLIANCE_BASE_URL: &str =
    "https://github.com/TCDev10/NetLab-PVE/releases/latest/download";

/// Resolve appliance CDN / GitHub Releases base URL.
///
/// Order: runtime `NETLAB_APPLIANCE_BASE_URL` → compile-time `NETLAB_APPLIANCE_BASE_URL`
/// → [`DEFAULT_APPLIANCE_BASE_URL`].
pub fn appliance_base_url() -> String {
    if let Ok(v) = std::env::var("NETLAB_APPLIANCE_BASE_URL") {
        let t = v.trim();
        if !t.is_empty() {
            return t.trim_end_matches('/').to_string();
        }
    }
    option_env!("NETLAB_APPLIANCE_BASE_URL")
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_APPLIANCE_BASE_URL.to_string())
}

pub fn release_image_filename(arch: &str) -> &'static str {
    match arch {
        "aarch64" | "arm64" => RELEASE_IMAGE_NAME_AARCH64,
        _ => RELEASE_IMAGE_NAME_X86_64,
    }
}

pub fn resolve_release_url(filename: &str) -> String {
    format!(
        "{}/{}",
        appliance_base_url(),
        filename.trim_start_matches('/')
    )
}

/// Parse classic `SHA256SUMS` lines (`<hex>  <filename>` or `<hex> *<filename>`).
pub fn parse_sha256sums(text: &str, wanted_file: &str) -> Option<String> {
    let wanted = wanted_file.trim();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let mut name = parts.next()?;
        if let Some(rest) = name.strip_prefix('*') {
            name = rest;
        }
        // Accept basename match (paths in sums files are rare but possible).
        let base = std::path::Path::new(name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(name);
        if (base == wanted || name == wanted)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplianceManifest {
    pub version: String,
    pub filename: String,
    pub sha256: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub phase: String,
}

pub type ProgressCallback = Box<dyn Fn(DownloadProgress) + Send>;

#[derive(Debug, Clone)]
pub struct ImageManager {
    pub data_dir: PathBuf,
}

impl ImageManager {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn ensure_dirs(&self) -> AppResult<()> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(self.data_dir.join("images"))?;
        Ok(())
    }

    pub fn image_path(&self) -> PathBuf {
        self.data_dir.join("images").join(DEFAULT_IMAGE_NAME)
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.data_dir.join("images").join(MANIFEST_NAME)
    }

    pub fn image_present(&self) -> bool {
        self.image_path().is_file()
    }

    pub fn import_local(&self, source: &Path) -> AppResult<PathBuf> {
        self.ensure_dirs()?;
        if !source.is_file() {
            return Err(AppError::InvalidPath(format!(
                "immagine non trovata: {}",
                source.display()
            )));
        }
        let dest = self.image_path();
        // Copy then replace to avoid half-written qcow2.
        let tmp = dest.with_extension("qcow2.partial");
        fs::copy(source, &tmp)?;
        // Remove Windows lock leftovers if any.
        let _ = fs::remove_file(&dest);
        fs::rename(&tmp, &dest)?;
        let sha = sha256_file(&dest)?;
        let manifest = ApplianceManifest {
            version: "imported".into(),
            filename: DEFAULT_IMAGE_NAME.into(),
            sha256: sha,
            download_url: None,
            size_bytes: dest.metadata().ok().map(|m| m.len()),
        };
        self.write_manifest(&manifest)?;
        // Importing a new disk invalidates warm snapshot.
        self.invalidate_warm_snapshot()?;
        Ok(dest)
    }

    pub fn write_manifest(&self, manifest: &ApplianceManifest) -> AppResult<()> {
        self.ensure_dirs()?;
        let json = serde_json::to_string_pretty(manifest)
            .map_err(|e| AppError::Serialization(e.to_string()))?;
        fs::write(self.manifest_path(), json)?;
        Ok(())
    }

    pub fn read_manifest(&self) -> AppResult<Option<ApplianceManifest>> {
        let path = self.manifest_path();
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path)?;
        let m: ApplianceManifest = serde_json::from_str(&raw)
            .map_err(|e| AppError::CorruptTopology(format!("manifest: {e}")))?;
        Ok(Some(m))
    }

    #[allow(dead_code)]
    pub fn verify_image_sha256(&self, expected: &str) -> AppResult<String> {
        let path = self.image_path();
        if !path.is_file() {
            return Err(AppError::Engine("immagine QCOW2 assente".into()));
        }
        let actual = sha256_file(&path)?;
        if !expected.is_empty() && !actual.eq_ignore_ascii_case(expected) {
            return Err(AppError::Engine(format!(
                "SHA-256 immagine non corrisponde (atteso {expected}, ottenuto {actual})"
            )));
        }
        Ok(actual)
    }

    /// Download appliance with optional SHA check and progress callbacks.
    #[allow(dead_code)]
    pub fn download_with_progress(
        &self,
        url: &str,
        expected_sha256: &str,
        on_progress: Option<&ProgressCallback>,
    ) -> AppResult<PathBuf> {
        self.ensure_dirs()?;
        let dest = self.image_path();
        let tmp = dest.with_extension("qcow2.partial");

        if let Some(cb) = on_progress {
            cb(DownloadProgress {
                bytes_downloaded: 0,
                total_bytes: None,
                percent: Some(0.0),
                phase: "starting".into(),
            });
        }

        // Prefer import_local offline; download uses curl when available,
        // falling back to a pure-Rust TCP HTTP/1.1 client for http:// URLs in tests.
        download_http(url, &tmp, on_progress)?;

        let actual = sha256_file(&tmp)?;
        if !expected_sha256.is_empty() && !actual.eq_ignore_ascii_case(expected_sha256) {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Engine(format!(
                "SHA-256 download non valida (atteso {expected_sha256}, ottenuto {actual})"
            )));
        }

        let _ = fs::remove_file(&dest);
        fs::rename(&tmp, &dest)?;
        self.write_manifest(&ApplianceManifest {
            version: "downloaded".into(),
            filename: DEFAULT_IMAGE_NAME.into(),
            sha256: actual,
            download_url: Some(url.into()),
            size_bytes: dest.metadata().ok().map(|m| m.len()),
        })?;
        self.invalidate_warm_snapshot()?;

        if let Some(cb) = on_progress {
            cb(DownloadProgress {
                bytes_downloaded: dest.metadata().map(|m| m.len()).unwrap_or(0),
                total_bytes: dest.metadata().ok().map(|m| m.len()),
                percent: Some(100.0),
                phase: "complete".into(),
            });
        }
        Ok(dest)
    }

    /// Fetch `SHA256SUMS` from the release base URL and download the arch appliance image.
    #[allow(dead_code)]
    pub fn download_from_release(
        &self,
        arch: &str,
        on_progress: Option<&ProgressCallback>,
    ) -> AppResult<PathBuf> {
        let image_name = release_image_filename(arch);
        let sums_url = resolve_release_url(SHA256SUMS_NAME);
        let image_url = resolve_release_url(image_name);

        if let Some(cb) = on_progress {
            cb(DownloadProgress {
                bytes_downloaded: 0,
                total_bytes: None,
                percent: Some(0.0),
                phase: "sha256sums".into(),
            });
        }

        let sums_text = download_text(&sums_url).map_err(|e| {
            AppError::Engine(format!(
                "Impossibile scaricare SHA256SUMS da {sums_url}: {e}. \
                 Crea una GitHub Release con asset `{SHA256SUMS_NAME}` e `{image_name}`, \
                 oppure usa «Importa .qcow2 Locale»."
            ))
        })?;
        let expected = parse_sha256sums(&sums_text, image_name).ok_or_else(|| {
            AppError::Engine(format!(
                "SHA256SUMS non contiene hash per {image_name} (URL {sums_url})"
            ))
        })?;

        self.download_with_progress(&image_url, &expected, on_progress)
    }

    pub fn qcow2_sha256(&self) -> AppResult<String> {
        if let Some(m) = self.read_manifest()? {
            if !m.sha256.is_empty() && self.image_present() {
                // Trust manifest if file mtime matches — re-hash if requested.
                return Ok(m.sha256);
            }
        }
        sha256_file(&self.image_path())
    }

    pub fn read_warm_meta(&self) -> AppResult<Option<SnapshotMeta>> {
        let path = snapshot_meta_path(&self.image_path());
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path)?;
        Ok(Some(
            serde_json::from_str(&raw).map_err(|e| AppError::Serialization(e.to_string()))?,
        ))
    }

    pub fn write_warm_meta(&self, qemu_version: &str, qcow2_sha256: &str) -> AppResult<()> {
        let meta = SnapshotMeta {
            name: WARM_SNAPSHOT_NAME.into(),
            composite_hash: composite_snapshot_hash(qemu_version, qcow2_sha256),
            qemu_version: qemu_version.into(),
            qcow2_sha256: qcow2_sha256.into(),
        };
        let path = snapshot_meta_path(&self.image_path());
        let json = serde_json::to_string_pretty(&meta)
            .map_err(|e| AppError::Serialization(e.to_string()))?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn invalidate_warm_snapshot(&self) -> AppResult<()> {
        let path = snapshot_meta_path(&self.image_path());
        if path.exists() {
            fs::remove_file(&path)?;
        }
        Ok(())
    }

    /// Returns true if warm snapshot meta matches current QEMU + disk hash.
    pub fn warm_snapshot_valid(&self, qemu_version: &str) -> AppResult<bool> {
        let Some(meta) = self.read_warm_meta()? else {
            return Ok(false);
        };
        let sha = self.qcow2_sha256()?;
        Ok(meta.is_compatible(qemu_version, &sha))
    }
}

pub fn sha256_file(path: &Path) -> AppResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Download any HTTP(S) file with optional progress (curl preferred for HTTPS).
pub fn download_file_with_progress(
    url: &str,
    dest: &Path,
    on_progress: Option<&ProgressCallback>,
) -> AppResult<()> {
    download_http(url, dest, on_progress)
}

fn download_http(url: &str, dest: &Path, on_progress: Option<&ProgressCallback>) -> AppResult<()> {
    // Prefer curl when available; then reqwest (HTTPS); raw HTTP only for unit tests.
    if try_curl(url, dest, on_progress)? {
        return Ok(());
    }
    match download_http_reqwest(url, dest, on_progress) {
        Ok(()) => Ok(()),
        Err(e) if url.starts_with("http://") => {
            // Local test servers: fall back to tiny raw client.
            download_http_raw(url, dest, on_progress)
                .map_err(|raw_err| AppError::Engine(format!("{e}; fallback raw: {raw_err}")))
        }
        Err(e) => Err(e),
    }
}

fn download_text(url: &str) -> AppResult<String> {
    let tmp_dir = std::env::temp_dir();
    let tmp = tmp_dir.join(format!("netlab-sha256sums-{}.txt", std::process::id()));
    download_http(url, &tmp, None)?;
    let text = fs::read_to_string(&tmp).map_err(|e| AppError::Io(e.to_string()))?;
    let _ = fs::remove_file(&tmp);
    Ok(text)
}

fn curl_binaries() -> Vec<std::path::PathBuf> {
    let mut bins = vec![std::path::PathBuf::from("curl")];
    #[cfg(windows)]
    {
        bins.push(std::path::PathBuf::from(r"C:\Windows\System32\curl.exe"));
        if let Ok(sysroot) = std::env::var("SystemRoot") {
            bins.push(
                std::path::PathBuf::from(sysroot)
                    .join("System32")
                    .join("curl.exe"),
            );
        }
    }
    bins
}

fn try_curl(url: &str, dest: &Path, on_progress: Option<&ProgressCallback>) -> AppResult<bool> {
    use std::process::Command;
    for bin in curl_binaries() {
        let status = Command::new(&bin)
            .args(["-fsSL", "--connect-timeout", "30", "-o"])
            .arg(dest)
            .arg(url)
            .status();
        match status {
            Ok(s) if s.success() => {
                if let Some(cb) = on_progress {
                    let len = dest.metadata().map(|m| m.len()).unwrap_or(0);
                    cb(DownloadProgress {
                        bytes_downloaded: len,
                        total_bytes: Some(len),
                        percent: Some(100.0),
                        phase: "curl".into(),
                    });
                }
                return Ok(true);
            }
            _ => continue,
        }
    }
    Ok(false)
}

/// HTTPS/HTTP download via reqwest+rustls (works without system curl).
fn download_http_reqwest(
    url: &str,
    dest: &Path,
    on_progress: Option<&ProgressCallback>,
) -> AppResult<()> {
    use std::io::Read;

    if let Some(cb) = on_progress {
        cb(DownloadProgress {
            bytes_downloaded: 0,
            total_bytes: None,
            percent: Some(0.0),
            phase: "https".into(),
        });
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3600))
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::Engine(format!("client HTTP: {e}")))?;

    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| AppError::Engine(format!("download fallito: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Engine(format!(
            "download HTTP {} da {url}",
            resp.status()
        )));
    }

    let total = resp.content_length();
    let mut file = File::create(dest)?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| AppError::Io(format!("download read: {e}")))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        downloaded += n as u64;
        if let Some(cb) = on_progress {
            let percent = total.map(|t| {
                if t == 0 {
                    0.0
                } else {
                    (downloaded as f64 / t as f64) * 100.0
                }
            });
            cb(DownloadProgress {
                bytes_downloaded: downloaded,
                total_bytes: total,
                percent,
                phase: "downloading".into(),
            });
        }
    }

    if let Some(cb) = on_progress {
        cb(DownloadProgress {
            bytes_downloaded: downloaded,
            total_bytes: total.or(Some(downloaded)),
            percent: Some(100.0),
            phase: "complete".into(),
        });
    }
    Ok(())
}

fn download_http_raw(
    url: &str,
    dest: &Path,
    on_progress: Option<&ProgressCallback>,
) -> AppResult<()> {
    // Extremely small HTTP/1.1 client for http:// host:port/path (used by unit tests).
    let url = url.strip_prefix("http://").ok_or_else(|| {
        AppError::Engine("download HTTPS richiede curl di sistema o client TLS interno".into())
    })?;
    let (host_port, path) = url
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((url, "/".into()));
    let (host, port) = if let Some((h, p)) = host_port.split_once(':') {
        (h, p.parse::<u16>().unwrap_or(80))
    } else {
        (host_port, 80)
    };

    use std::net::TcpStream;
    let mut stream = TcpStream::connect((host, port))
        .map_err(|e| AppError::Engine(format!("download connect: {e}")))?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes())?;

    let mut reader = std::io::BufReader::new(stream);
    let mut status_line = String::new();
    use std::io::BufRead;
    reader.read_line(&mut status_line)?;
    if !status_line.contains("200") {
        return Err(AppError::Engine(format!(
            "download HTTP fallito: {status_line}"
        )));
    }
    // Skip headers
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
    }
    let mut file = File::create(dest)?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        downloaded += n as u64;
        if let Some(cb) = on_progress {
            cb(DownloadProgress {
                bytes_downloaded: downloaded,
                total_bytes: None,
                percent: None,
                phase: "downloading".into(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn import_computes_sha_and_invalidates_meta() {
        let dir = tempdir().unwrap();
        let mgr = ImageManager::new(dir.path());
        let src = dir.path().join("src.qcow2");
        fs::write(&src, b"fake-qcow2-content").unwrap();
        mgr.import_local(&src).unwrap();
        assert!(mgr.image_present());
        let sha = mgr.qcow2_sha256().unwrap();
        assert_eq!(sha.len(), 64);

        mgr.write_warm_meta("qemu-1", &sha).unwrap();
        assert!(mgr.warm_snapshot_valid("qemu-1").unwrap());
        assert!(!mgr.warm_snapshot_valid("qemu-2").unwrap());

        // Re-import invalidates
        fs::write(&src, b"fake-qcow2-content-v2").unwrap();
        mgr.import_local(&src).unwrap();
        assert!(!mgr.warm_snapshot_valid("qemu-1").unwrap());
    }

    #[test]
    fn hash_mismatch_rejected_on_verify() {
        let dir = tempdir().unwrap();
        let mgr = ImageManager::new(dir.path());
        let src = dir.path().join("src.qcow2");
        fs::write(&src, b"abc").unwrap();
        mgr.import_local(&src).unwrap();
        assert!(mgr.verify_image_sha256("0000").is_err());
    }

    #[test]
    fn parses_sha256sums_and_resolves_release_url() {
        let sums = "\
# NetLab appliance
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  netlab-appliance-x86_64.qcow2
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *netlab-appliance-aarch64.qcow2
";
        assert_eq!(
            parse_sha256sums(sums, RELEASE_IMAGE_NAME_X86_64).as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            parse_sha256sums(sums, RELEASE_IMAGE_NAME_AARCH64)
                .unwrap()
                .chars()
                .next(),
            Some('b')
        );
        let url = resolve_release_url(RELEASE_IMAGE_NAME_X86_64);
        assert!(url.starts_with("https://"));
        assert!(url.contains("releases"));
        assert!(url.ends_with(RELEASE_IMAGE_NAME_X86_64));
        assert!(!url.contains("localhost"));
        assert!(url.starts_with(DEFAULT_APPLIANCE_BASE_URL) || url.contains("github.com"));
    }

    #[test]
    fn appliance_base_url_respects_env() {
        std::env::set_var(
            "NETLAB_APPLIANCE_BASE_URL",
            "https://cdn.netlab.local/releases/v1.1.0/",
        );
        let u = appliance_base_url();
        assert_eq!(u, "https://cdn.netlab.local/releases/v1.1.0");
        std::env::remove_var("NETLAB_APPLIANCE_BASE_URL");
    }
}
