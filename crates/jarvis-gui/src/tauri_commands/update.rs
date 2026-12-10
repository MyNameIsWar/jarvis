// Update from inside the app: check the latest GitHub release, download the
// quick patch (or the full installer) and hand over to it.
//
// Release assets are made by .github/workflows/release-windows.yml:
//   Jarvis-patch.zip            executables and command packs + update.cmd
//   Jarvis_<ver>_x64-setup.exe  full installer
// A release whose notes contain "[installer]" is installed with the full
// installer (use it when models, sounds or DLLs changed).

use std::path::PathBuf;

use jarvis_core::config;
use serde::{Deserialize, Serialize};

const RELEASES_API: &str = "https://api.github.com/repos/MyNameIsWar/jarvis/releases/latest";

#[derive(Serialize, Clone, Debug)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    /// "patch" or "installer"
    pub kind: String,
    pub url: String,
    pub size: u64,
    pub notes: String,
    pub page: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn version_tuple(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-'])
        .map_while(|p| p.parse::<u64>().ok())
        .collect()
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("jarvis-updater")
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())
}

fn check() -> Result<UpdateInfo, String> {
    let current = config::APP_VERSION.unwrap_or("0.0.0").to_string();
    let resp = client()?
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| e.to_string())?;
    if resp.status().as_u16() == 404 {
        return Err("no published releases yet".into());
    }
    let release: Release = resp.error_for_status().map_err(|e| e.to_string())?.json().map_err(|e| e.to_string())?;

    let notes = release.body.unwrap_or_default();
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let available = version_tuple(&latest) > version_tuple(&current);

    let patch = release.assets.iter().find(|a| a.name.eq_ignore_ascii_case("Jarvis-patch.zip"));
    let installer = release.assets.iter().find(|a| a.name.to_lowercase().ends_with("-setup.exe"));
    let wants_installer = notes.contains("[installer]");
    let (kind, asset) = match (patch, installer) {
        (Some(p), _) if !wants_installer => ("patch", Some(p)),
        (_, Some(i)) => ("installer", Some(i)),
        (Some(p), None) => ("patch", Some(p)),
        (None, None) => ("installer", None),
    };

    Ok(UpdateInfo {
        current,
        latest,
        available: available && asset.is_some(),
        kind: kind.to_string(),
        url: asset.map(|a| a.browser_download_url.clone()).unwrap_or_default(),
        size: asset.map(|a| a.size).unwrap_or(0),
        notes,
        page: release.html_url,
    })
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(check).await.map_err(|e| e.to_string())?
}

fn download(url: &str, to: &PathBuf) -> Result<(), String> {
    if !url.starts_with("https://github.com/MyNameIsWar/jarvis/releases/download/") {
        return Err("unexpected download address".into());
    }
    let mut resp = client()?.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp, &mut file).map_err(|e| e.to_string())?;
    Ok(())
}

fn install(kind: &str, url: &str) -> Result<(), String> {
    let work = std::env::temp_dir().join("jarvis-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let install_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("install folder not found")?
        .to_path_buf();

    match kind {
        "patch" => {
            let zip = work.join("Jarvis-patch.zip");
            download(url, &zip)?;
            let out = work.join("patch");
            let status = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"])
                .arg(format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    zip.display(),
                    out.display()
                ))
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("could not unpack the update".into());
            }
            let script = out.join("update.cmd");
            if !script.is_file() {
                return Err("update.cmd is missing in the patch".into());
            }
            // update.cmd closes Jarvis, copies the files and starts it again
            std::process::Command::new("cmd")
                .arg("/c")
                .arg("start")
                .arg("")
                .arg(&script)
                .arg(&install_dir)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        _ => {
            let exe = work.join("Jarvis-setup.exe");
            download(url, &exe)?;
            let _ = std::process::Command::new("taskkill").args(["/IM", "jarvis-app.exe", "/F"]).status();
            std::process::Command::new(&exe).spawn().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Download and start the update. The app closes itself right after this returns.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle, kind: String, url: String) -> Result<(), String> {
    let is_patch = kind == "patch";
    tauri::async_runtime::spawn_blocking(move || install(&kind, &url))
        .await
        .map_err(|e| e.to_string())??;
    if !is_patch {
        app.exit(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::version_tuple;

    #[test]
    fn compares_versions() {
        assert!(version_tuple("v0.3.1") > version_tuple("0.3.0"));
        assert!(version_tuple("0.10.0") > version_tuple("0.9.9"));
        assert!(version_tuple("v0.3.0") == version_tuple("0.3.0"));
    }
}
