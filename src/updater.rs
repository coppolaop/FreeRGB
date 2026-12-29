use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::{
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

const API: &str = "https://api.github.com/repos/coppolaop/FreeRGB/releases/latest";
const DOWNLOAD: &str = "https://github.com/coppolaop/FreeRGB/releases/download/";
const HIDDEN: u32 = 0x08000000;

#[derive(Clone, Deserialize)]
pub struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}
#[derive(Deserialize)]
pub struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Clone, Serialize)]
pub struct Update {
    pub version: String,
    #[serde(skip)]
    zip: Asset,
    #[serde(skip)]
    checksum: Asset,
}
#[derive(Default)]
pub struct State {
    pub busy: AtomicBool,
    pub available: Mutex<Option<Update>>,
}

fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<_> = text.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut result = [0; 3];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty()
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        result[i] = part.parse().ok()?;
        if result[i] > 65535 {
            return None;
        }
    }
    Some(result)
}

fn select(release: Release, current: &str) -> Result<Option<Update>, String> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release
        .tag_name
        .strip_prefix('v')
        .ok_or("Tag de release inválida")?;
    let next = version(tag).ok_or("Versão de release inválida")?;
    if next <= version(current).ok_or("Versão local inválida")? {
        return Ok(None);
    }
    let filename = format!("FreeRGB-v{tag}-windows-x64.zip");
    let find = |name: &str, max: u64| -> Option<Asset> {
        let matches: Vec<_> = release.assets.iter().filter(|a| a.name == name).collect();
        if matches.len() != 1 {
            return None;
        }
        let asset = matches[0];
        (asset.size > 0
            && asset.size <= max
            && asset.browser_download_url == format!("{DOWNLOAD}{}/{name}", release.tag_name))
        .then(|| asset.clone())
    };
    let Some(zip) = find(&filename, 200 * 1024 * 1024) else {
        return Ok(None);
    };
    let Some(checksum) = find(&format!("{filename}.sha256"), 1024) else {
        return Ok(None);
    };
    Ok(Some(Update {
        version: tag.to_owned(),
        zip,
        checksum,
    }))
}

pub fn powershell() -> Command {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut command =
        Command::new(PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    command
        .creation_flags(HIDDEN)
        .env_remove("PSModulePath")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
        ]);
    command
}

pub fn check() -> Result<Option<Update>, String> {
    let result = powershell().arg("-Command").arg(format!(r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
try {{
  $r=Invoke-WebRequest -UseBasicParsing -Uri '{API}' -Headers @{{'Accept'='application/vnd.github+json';'User-Agent'='FreeRGB'}} -TimeoutSec 20
  [Console]::Write($r.Content)
}} catch {{
  if ($_.Exception.Response.StatusCode.value__ -eq 404) {{ [Console]::Write('null'); exit 0 }}
  [Console]::Error.Write('Não foi possível consultar as releases. Verifique a conexão e tente novamente.'); exit 1
}}
"#)).output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
    }
    let release: Option<Release> =
        serde_json::from_slice(&result.stdout).map_err(|_| "Resposta de release inválida")?;
    release
        .map(|r| select(r, env!("CARGO_PKG_VERSION")))
        .transpose()
        .map(Option::flatten)
}

pub fn stage(update: &Update) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = exe.parent().ok_or("Pasta do aplicativo indisponível")?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let stage = root.join(format!(".freergb-update-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&stage)
        .map_err(|_| "Não foi possível preparar a atualização na pasta do aplicativo")?;
    let result = (|| {
        // BOM keeps Portuguese messages readable in Windows PowerShell 5.1.
        std::fs::write(
            stage.join("download.ps1"),
            format!("\u{feff}{}", include_str!("../tools/update-download.ps1")),
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            stage.join("apply.ps1"),
            format!("\u{feff}{}", include_str!("../tools/update-apply.ps1")),
        )
        .map_err(|e| e.to_string())?;
        let output = powershell()
            .arg("-File")
            .arg(stage.join("download.ps1"))
            .arg("-Stage")
            .arg(&stage)
            .arg("-Version")
            .arg(&update.version)
            .arg("-ZipUrl")
            .arg(&update.zip.browser_download_url)
            .arg("-ChecksumUrl")
            .arg(&update.checksum.browser_download_url)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        Ok(stage.clone())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    result
}

pub fn launch(stage: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = powershell();
    command
        .arg("-File")
        .arg(stage.join("apply.ps1"))
        .arg("-Stage")
        .arg(stage)
        .arg("-Executable")
        .arg(exe)
        .arg("-ParentId")
        .arg(std::process::id().to_string());
    if std::env::args().any(|a| a == "--tray") {
        command.arg("-Tray");
    }
    if std::env::args().any(|a| a == "--stream-deck") {
        command.arg("-StreamDeck");
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    for _ in 0..100 {
        if stage.join("ready").exists() {
            return Ok(());
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("O atualizador não iniciou. O aplicativo permanece aberto.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("O atualizador não respondeu. Tente novamente.".into())
}

pub struct Busy<'a>(pub &'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(tag: &str) -> Release {
        let name = format!("FreeRGB-{tag}-windows-x64.zip");
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: [name.clone(), format!("{name}.sha256")]
                .into_iter()
                .map(|name| Asset {
                    browser_download_url: format!("{DOWNLOAD}{tag}/{name}"),
                    name,
                    size: 100,
                })
                .collect(),
        }
    }
    #[test]
    fn semver_order_and_current_version() {
        assert!(select(fixture("v0.10.0"), "0.9.9").unwrap().is_some());
        for tag in ["v0.3.0", "v0.2.9"] {
            assert!(select(fixture(tag), "0.3.0").unwrap().is_none());
        }
        for value in ["01.2.3", "1.2.3-rc.1", "1.2", "1.2.3.4", "1.2.65536"] {
            assert!(version(value).is_none());
        }
    }
    #[test]
    fn only_complete_stable_official_assets() {
        let mut release = fixture("v1.0.0");
        release.prerelease = true;
        assert!(select(release, "0.3.0").unwrap().is_none());
        let mut release = fixture("v1.0.0");
        release.draft = true;
        assert!(select(release, "0.3.0").unwrap().is_none());
        let mut release = fixture("v1.0.0");
        release.assets.pop();
        assert!(select(release, "0.3.0").unwrap().is_none());
        let mut release = fixture("v1.0.0");
        release.assets[0].browser_download_url = "https://example.com/evil.zip".into();
        assert!(select(release, "0.3.0").unwrap().is_none());
        let mut release = fixture("v1.0.0");
        release.assets.push(release.assets[0].clone());
        assert!(select(release, "0.3.0").unwrap().is_none());
    }
}
