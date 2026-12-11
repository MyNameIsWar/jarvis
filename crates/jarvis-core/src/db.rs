pub mod structs;
pub mod manager;

use crate::{config, APP_CONFIG_DIR};

use log::info;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

pub use manager::SettingsManager;

fn get_db_file_path() -> PathBuf {
    PathBuf::from(format!(
        "{}/{}",
        APP_CONFIG_DIR.get().unwrap().display(),
        config::DB_FILE_NAME
    ))
}

// the GUI and the assistant are separate processes with their own copy of the
// settings: remember the file's mtime to notice when the other one saved.
static LAST_MTIME: parking_lot::Mutex<Option<std::time::SystemTime>> = parking_lot::Mutex::new(None);

fn file_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(get_db_file_path()).and_then(|m| m.modified()).ok()
}

fn read_file() -> Option<structs::Settings> {
    let db_file = File::open(get_db_file_path()).ok()?;
    serde_json::from_reader(BufReader::new(db_file)).ok()
}

/// Reload `target` from disk if another process saved the settings since we
/// last loaded or saved them. Returns true when something was reloaded.
pub fn sync_from_disk(target: &parking_lot::RwLock<structs::Settings>) -> bool {
    if APP_CONFIG_DIR.get().is_none() {
        return false;
    }
    let now = file_mtime();
    {
        let mut last = LAST_MTIME.lock();
        if now.is_none() || *last == now {
            return false;
        }
        *last = now;
    }
    match read_file() {
        Some(fresh) => {
            *target.write() = fresh;
            info!("Settings changed on disk, reloaded.");
            true
        }
        None => false,
    }
}

pub fn init_settings() -> structs::Settings {
    let db_file_path = get_db_file_path();
    *LAST_MTIME.lock() = file_mtime();

    info!(
        "Loading settings db file located at: {}",
        db_file_path.display()
    );

    if db_file_path.exists() {
        if let Ok(db_file) = File::open(&db_file_path) {
            let reader = BufReader::new(db_file);
            if let Ok(settings) = serde_json::from_reader(reader) {
                info!("Settings loaded.");
                return settings;
            }
        }
    }

    warn!("No settings file found or there was an error parsing it. Creating default struct.");
    structs::Settings::default()
}

/// init settings and return a SettingsManager ready to use
pub fn init() -> SettingsManager {
    let settings = init_settings();
    SettingsManager::new(settings)
}

pub fn save_settings(settings: &structs::Settings) -> Result<(), std::io::Error> {
    let db_file_path = get_db_file_path();

    std::fs::write(
        &db_file_path,
        serde_json::to_string_pretty(&settings).unwrap(),
    )?;
    *LAST_MTIME.lock() = file_mtime();

    info!("Settings saved to: {:#}", db_file_path.display());
    Ok(())
}
