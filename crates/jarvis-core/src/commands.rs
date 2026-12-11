use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;
use std::time::Duration;
use std::process::{Child, Command};

use seqdiff::ratio;

mod structs;
pub use structs::*;

pub mod steps;
pub mod phrases;
pub mod laitis;
#[cfg(feature = "steps")]
pub mod runner;
#[cfg(feature = "steps")]
pub mod browser;
#[cfg(feature = "steps")]
mod aim;
#[cfg(feature = "steps")]
mod uia;

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::{config, i18n, APP_CONFIG_DIR, APP_DIR};

#[cfg(feature = "lua")]
use crate::lua::{self, SandboxLevel, CommandContext};

// ### COMMAND PACKS
//
// Bundled packs live in <app>/resources/commands, user packs in <config>/commands.
// A user pack with the same folder name replaces the bundled one (that is how
// edits to bundled packs are saved). Disabled packs are listed in
// <config>/commands/packs.toml.

const PACKS_STATE_FILE: &str = "packs.toml";

static COMMANDS: Lazy<RwLock<Arc<Vec<JCommandsList>>>> = Lazy::new(|| RwLock::new(Arc::new(Vec::new())));

/// Currently loaded (enabled) command packs.
pub fn list() -> Arc<Vec<JCommandsList>> {
    COMMANDS.read().clone()
}

/// Replace the loaded command packs.
pub fn set_list(commands: Vec<JCommandsList>) {
    *COMMANDS.write() = Arc::new(commands);
}

pub fn bundled_dir() -> PathBuf {
    APP_DIR.join(config::COMMANDS_PATH)
}

pub fn user_dir() -> Option<PathBuf> {
    APP_CONFIG_DIR.get().map(|d| d.join("commands"))
}

#[derive(Serialize, Deserialize, Default)]
struct PacksState {
    #[serde(default)]
    disabled: Vec<String>,
}

fn read_packs_state() -> PacksState {
    user_dir()
        .and_then(|d| fs::read_to_string(d.join(PACKS_STATE_FILE)).ok())
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default()
}

pub fn is_pack_enabled(name: &str) -> bool {
    !read_packs_state().disabled.iter().any(|d| d == name)
}

pub fn set_pack_enabled(name: &str, enabled: bool) -> Result<(), String> {
    let dir = user_dir().ok_or("config directory is not initialized")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut state = read_packs_state();
    state.disabled.retain(|d| d != name);
    if !enabled {
        state.disabled.push(name.to_string());
    }
    state.disabled.sort();
    let content = toml::to_string(&state).map_err(|e| e.to_string())?;
    fs::write(dir.join(PACKS_STATE_FILE), content).map_err(|e| e.to_string())
}

/// A command pack as shown in the command builder.
#[derive(Serialize, Debug, Clone)]
pub struct PackInfo {
    /// folder name, also the pack id
    pub name: String,
    pub path: PathBuf,
    /// shipped with the app (not created by the user)
    pub bundled: bool,
    /// a bundled pack that the user edited (saved in the user folder)
    pub modified: bool,
    pub enabled: bool,
    pub commands: Vec<JCommand>,
    /// set when command.toml cannot be read
    pub error: Option<String>,
}

pub fn read_pack(dir: &Path) -> Result<JCommandsList, String> {
    let toml_file = dir.join("command.toml");
    let content = fs::read_to_string(&toml_file)
        .map_err(|e| format!("Failed to read {}: {}", toml_file.display(), e))?;
    let file: JCommandsList = toml::from_str(&content)
        .map_err(|e| format!("Failed to parse {}: {}", toml_file.display(), e))?;
    Ok(JCommandsList { path: dir.to_path_buf(), commands: file.commands })
}

fn pack_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(root)
        .map(|entries| entries.flatten()
            .map(|e| e.path())
            .filter(|p| p.join("command.toml").is_file())
            .filter_map(|p| Some((p.file_name()?.to_string_lossy().to_string(), p)))
            .collect())
        .unwrap_or_default();
    dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    dirs
}

/// All packs, enabled or not, with user packs replacing bundled ones.
pub fn scan_packs() -> Vec<PackInfo> {
    let state = read_packs_state();
    let bundled = pack_dirs(&bundled_dir());
    let user = user_dir().map(|d| pack_dirs(&d)).unwrap_or_default();

    let mut names: Vec<String> = bundled.iter().chain(user.iter()).map(|(n, _)| n.clone()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();

    names.into_iter().map(|name| {
        let bundled_path = bundled.iter().find(|(n, _)| *n == name).map(|(_, p)| p.clone());
        let user_path = user.iter().find(|(n, _)| *n == name).map(|(_, p)| p.clone());
        let path = user_path.clone().or(bundled_path.clone()).unwrap();
        let (commands, error) = match read_pack(&path) {
            Ok(list) => (list.commands, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        PackInfo {
            enabled: !state.disabled.contains(&name),
            bundled: bundled_path.is_some(),
            modified: bundled_path.is_some() && user_path.is_some(),
            name,
            path,
            commands,
            error,
        }
    }).collect()
}

/// Enabled command packs, ready for the assistant.
pub fn parse_commands() -> Result<Vec<JCommandsList>, String> {
    let commands: Vec<JCommandsList> = scan_packs()
        .into_iter()
        .filter(|p| {
            if let Some(e) = &p.error {
                warn!("{}", e);
            }
            p.enabled && p.error.is_none()
        })
        .map(|p| JCommandsList { path: p.path, commands: p.commands })
        .collect();

    if commands.is_empty() {
        Err("No commands found".into())
    } else {
        info!("Loaded {} command pack(s)", commands.len());
        Ok(commands)
    }
}

/// Changes whenever a user pack (`command.toml`) or the enabled/disabled state (`packs.toml`)
/// changes on disk. The assistant polls it to pick up edits even without the GUI connected.
pub fn user_files_fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let Some(dir) = user_dir() else { return 0 };
    let stamp = |path: &Path, hasher: &mut std::collections::hash_map::DefaultHasher| {
        path.hash(hasher);
        if let Ok(meta) = fs::metadata(path) {
            meta.len().hash(hasher);
            meta.modified().ok().hash(hasher);
        }
    };
    stamp(&dir.join(PACKS_STATE_FILE), &mut hasher);
    stamp(&dir.join(phrases::SYNONYMS_FILE), &mut hasher);
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut packs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        packs.sort();
        for pack in packs {
            stamp(&pack.join("command.toml"), &mut hasher);
        }
    }
    hasher.finish()
}

/// The user copy of a pack, created on first edit (scripts and other files of a bundled pack are copied).
fn ensure_user_pack(name: &str) -> Result<PathBuf, String> {
    validate_pack_name(name)?;
    let dir = user_dir().ok_or("config directory is not initialized")?.join(name);
    let bundled = bundled_dir().join(name);
    if !dir.exists() && bundled.is_dir() {
        copy_dir(&bundled, &dir).map_err(|e| format!("Failed to copy {}: {}", bundled.display(), e))?;
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Where a pack lives now: the user copy if there is one, otherwise the bundled pack.
pub fn pack_dir(name: &str) -> Result<PathBuf, String> {
    validate_pack_name(name)?;
    if let Some(user) = user_dir().map(|d| d.join(name)).filter(|d| d.is_dir()) {
        return Ok(user);
    }
    let bundled = bundled_dir().join(name);
    if bundled.is_dir() {
        Ok(bundled)
    } else {
        Err(format!("pack `{}` not found", name))
    }
}

const EDITABLE_EXTENSIONS: [&str; 4] = ["lua", "ahk", "txt", "bat"];

/// A script path inside a pack: relative, no `..`, an editable text file type.
fn checked_pack_file(rel: &str) -> Result<PathBuf, String> {
    let rel = Path::new(rel.trim());
    let ext = rel.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let safe = !rel.as_os_str().is_empty()
        && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        && EDITABLE_EXTENSIONS.contains(&ext.as_str());
    if safe {
        Ok(rel.to_path_buf())
    } else {
        Err(format!("cannot edit `{}`: only .lua, .ahk, .bat and .txt files inside the pack", rel.display()))
    }
}

/// Read a script of a pack (for the editor). A missing file reads as empty text.
pub fn read_pack_file(pack: &str, rel: &str) -> Result<String, String> {
    let path = pack_dir(pack)?.join(checked_pack_file(rel)?);
    match fs::read(&path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {}", path.display(), e)),
    }
}

/// Write a script of a pack (into the user copy).
pub fn write_pack_file(pack: &str, rel: &str, text: &str) -> Result<PathBuf, String> {
    let rel = checked_pack_file(rel)?;
    let path = ensure_user_pack(pack)?.join(&rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // AutoHotkey v1 reads UTF-8 scripts correctly only with a BOM
    let mut bytes = Vec::new();
    if rel.extension().map_or(false, |e| e.eq_ignore_ascii_case("ahk")) {
        bytes.extend_from_slice(b"\xEF\xBB\xBF");
    }
    bytes.extend_from_slice(text.as_bytes());
    fs::write(&path, bytes).map_err(|e| format!("{}: {}", path.display(), e))?;
    Ok(path)
}

/// Save a pack to the user folder (creating an override for bundled packs).
pub fn save_pack(name: &str, commands: &[JCommand]) -> Result<PathBuf, String> {
    validate_pack_name(name)?;
    let dir = user_dir().ok_or("config directory is not initialized")?.join(name);

    ensure_user_pack(name)?;

    for cmd in commands {
        if cmd.cmd_type == "steps" {
            steps::parse_blocks(&cmd.steps).map_err(|e| format!("{}: {}", cmd.id, e))?;
        }
    }

    let list = JCommandsList { path: dir.clone(), commands: commands.to_vec() };
    let content = toml::to_string(&list).map_err(|e| e.to_string())?;
    fs::write(dir.join("command.toml"), content).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Import a Laitis Save.json: every collection becomes a user pack named "Laitis - <name>".
/// Packs with the same name are replaced, so importing again updates them.
pub fn import_laitis(file: &Path) -> Result<laitis::ImportStats, String> {
    let bytes = fs::read(file).map_err(|e| format!("{}: {}", file.display(), e))?;
    let text = String::from_utf8_lossy(&bytes);
    let (packs, stats) = laitis::convert(&text)?;
    for pack in &packs {
        save_pack(&pack.name, &pack.commands)?;
        set_pack_enabled(&pack.name, pack.enabled)?;
    }
    Ok(stats)
}

/// Delete a user pack. For an edited bundled pack this restores the original.
pub fn delete_user_pack(name: &str) -> Result<(), String> {
    validate_pack_name(name)?;
    let dir = user_dir().ok_or("config directory is not initialized")?.join(name);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Rename a user pack folder (bundled packs keep their names).
pub fn rename_user_pack(old: &str, new: &str) -> Result<(), String> {
    validate_pack_name(old)?;
    validate_pack_name(new)?;
    if bundled_dir().join(old).is_dir() {
        return Err("bundled packs cannot be renamed".into());
    }
    let root = user_dir().ok_or("config directory is not initialized")?;
    if root.join(new).exists() || bundled_dir().join(new).exists() {
        return Err(format!("pack `{}` already exists", new));
    }
    fs::rename(root.join(old), root.join(new)).map_err(|e| e.to_string())?;
    if !is_pack_enabled(old) {
        set_pack_enabled(old, true)?;
        set_pack_enabled(new, false)?;
    }
    Ok(())
}

fn validate_pack_name(name: &str) -> Result<(), String> {
    let bad = name.trim().is_empty()
        || name == "." || name == ".."
        || name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'));
    if bad {
        Err(format!("invalid pack name `{}`", name))
    } else {
        Ok(())
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}


pub fn commands_hash(commands: &[JCommandsList]) -> String {
    use sha2::{Sha256, Digest};
    
    let mut hasher = Sha256::new();
    
    let lang = i18n::get_language();
    hasher.update(lang.as_bytes());
    hasher.update(b"|");

    // collect all command ids and phrases for current language, sorted
    let mut all_data: Vec<(&str, _)> = commands.iter()
        .flat_map(|ac| ac.commands.iter().map(|c| (c.id.as_str(), c.get_phrases(&lang))))
        .collect();
    all_data.sort_by_key(|(id, _)| *id);
    
    for (id, phrases) in all_data {
        hasher.update(id.as_bytes());
        for phrase in phrases.iter() {
            hasher.update(phrase.as_bytes());
        }
    }
    
    format!("{:x}", hasher.finalize())
}


pub fn fetch_command<'a>(
    phrase: &str,
    commands: &'a [JCommandsList],
) -> Option<(&'a PathBuf, &'a JCommand)> {
    let lang = i18n::get_language();

    let phrase = phrase.trim().to_lowercase();
    if phrase.is_empty() {
        return None;
    }

    let phrase_chars: Vec<char> = phrase.chars().collect();
    let phrase_words: Vec<&str> = phrase.split_whitespace().collect();

    let mut result: Option<(&PathBuf, &JCommand)> = None;
    let mut best_score = config::CMD_RATIO_THRESHOLD;

    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            let cmd_phrases = cmd.get_phrase_variants(&lang);
            
            for (cmd_phrase, derived) in cmd_phrases.iter() {
                let cmd_phrase_lower = cmd_phrase.trim().to_lowercase();
                let cmd_phrase_chars: Vec<char> = cmd_phrase_lower.chars().collect();
                
                // character-level similarity
                let char_ratio = ratio(&phrase_chars, &cmd_phrase_chars);
                
                // word-level similarity
                let cmd_words: Vec<&str> = cmd_phrase_lower.split_whitespace().collect();
                let word_score = word_overlap_score(&phrase_words, &cmd_words);
                
                // combined score
                let mut score = (char_ratio * 0.6) + (word_score * 0.4);
                // a phrase written in the command beats one made up from synonyms
                if *derived {
                    score -= 0.5;
                }
                
                // early exit on perfect match
                if score >= 99.0 && !*derived {
                    debug!("Perfect match: '{}' -> '{}'", phrase, cmd_phrase_lower);
                    return Some((&cmd_list.path, cmd));
                }
                
                if score > best_score {
                    best_score = score;
                    result = Some((&cmd_list.path, cmd));
                }
            }
        }
    }

    if let Some((_, cmd)) = result {
        info!("Fuzzy match: '{}' -> cmd '{}' (score: {:.1}%)", phrase, cmd.id, best_score);
    } else {
        debug!("No match for '{}' (best: {:.1}%)", phrase, best_score);
    }
    
    result
}


fn word_overlap_score(input_words: &[&str], cmd_words: &[&str]) -> f64 {
    if input_words.is_empty() || cmd_words.is_empty() {
        return 0.0;
    }

    let mut matched = 0.0;
    
    // pre-compute cmd word chars to avoid repeated allocations
    let cmd_word_chars: Vec<Vec<char>> = cmd_words
        .iter()
        .map(|w| w.chars().collect())
        .collect();
    
    for input_word in input_words {
        let input_chars: Vec<char> = input_word.chars().collect();
        
        let best_word_match = cmd_word_chars
            .iter()
            .map(|cw| ratio(&input_chars, cw))
            .fold(0.0_f64, f64::max);
        
        if best_word_match > 70.0 {
            matched += best_word_match / 100.0;
        }
    }

    let max_words = input_words.len().max(cmd_words.len()) as f64;
    (matched / max_words) * 100.0
}




pub fn execute_exe(exe: &str, args: &[String]) -> std::io::Result<Child> {
    Command::new(exe).args(args).spawn()
}

// Locate an AutoHotkey v1 interpreter (bundled scripts use v1 syntax).
// Order: AHK_PATH env var, PATH, then default install locations.
pub fn find_ahk_interpreter() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AHK_PATH") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }

    // shipped with the installer
    let bundled = APP_DIR.join("resources").join("autohotkey").join("AutoHotkey.exe");
    if bundled.is_file() {
        return Some(bundled);
    }

    const NAMES: [&str; 4] = ["AutoHotkeyU64.exe", "AutoHotkey.exe", "AutoHotkeyU32.exe", "AutoHotkeyA32.exe"];

    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in NAMES {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        let Some(base) = std::env::var_os(var) else { continue };
        let ahk_dir = if var == "LOCALAPPDATA" {
            PathBuf::from(base).join("Programs").join("AutoHotkey")
        } else {
            PathBuf::from(base).join("AutoHotkey")
        };

        // AutoHotkey v1 installer layout
        for name in NAMES {
            let candidate = ahk_dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        // AutoHotkey v2 installer keeps v1 in a versioned subfolder, e.g. "v1.1.37.02"
        if let Ok(entries) = fs::read_dir(&ahk_dir) {
            let mut v1_dirs: Vec<PathBuf> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("v1")))
                .collect();
            v1_dirs.sort();
            for dir in v1_dirs.iter().rev() {
                for name in NAMES {
                    let candidate = dir.join(name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

pub fn execute_cli(cmd: &str, args: &[String]) -> std::io::Result<Child> {
    debug!("Spawning: cmd /C {} {:?}", cmd, args);

    if cfg!(target_os = "windows") {
        Command::new("cmd").arg("/C").arg(cmd).args(args).spawn()
    } else {
        Command::new("sh").arg("-c").arg(cmd).args(args).spawn()
    }
}

pub fn execute_command(cmd_path: &PathBuf, cmd_config: &JCommand, phrase: Option<&str>, slots: Option<&HashMap<String, SlotValue>>) -> Result<bool, String> {
    // execute command by the type
    match cmd_config.cmd_type.as_str() {

        // BRUH
        "voice" => Ok(true),

        // command builder
        #[cfg(feature = "steps")]
        "steps" if runner::is_interactive(cmd_config) => runner::run_detached(
            cmd_path.to_path_buf(),
            cmd_config.clone(),
            phrase.map(|p| p.to_string()),
            slots.cloned(),
        ),
        #[cfg(feature = "steps")]
        "steps" => runner::run(cmd_path, cmd_config, phrase, slots),
        
        // LUA command
        #[cfg(feature = "lua")]
        "lua" => {
            execute_lua_command(cmd_path, cmd_config, phrase, slots)
        }

        // AutoHotkey command
        // @TODO: Consider adding ahk source files execution?
        "ahk" => {
            let exe_path_absolute = Path::new(&cmd_config.exe_path);
            let exe_path_local = cmd_path.join(&cmd_config.exe_path);

            let exe_path = if exe_path_absolute.exists() {
                exe_path_absolute
            } else {
                exe_path_local.as_path()
            };

            // the compiled .exe is used unless the .ahk source was edited after it was built
            let script_path = exe_path.with_extension("ahk");
            let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
            let source_is_newer = match (modified(&script_path), modified(exe_path)) {
                (Some(src), Some(exe)) => src > exe,
                _ => false,
            };
            if exe_path.exists() && !source_is_newer {
                return execute_exe(&exe_path.to_string_lossy(), &cmd_config.exe_args)
                    .map(|_| true)
                    .map_err(|e| format!("AHK process spawn error: {}", e));
            }

            if !script_path.exists() {
                return Err(format!("AHK command not found: neither {} nor {} exist",
                    exe_path.display(), script_path.display()));
            }

            let interpreter = find_ahk_interpreter().ok_or_else(|| format!(
                "Compiled {} is missing and AutoHotkey v1 is not installed (or set AHK_PATH) to run {}",
                exe_path.display(), script_path.display()))?;

            let mut args = vec![script_path.to_string_lossy().to_string()];
            args.extend(cmd_config.exe_args.iter().cloned());

            info!("Running AHK script {} via {}", script_path.display(), interpreter.display());
            execute_exe(&interpreter.to_string_lossy(), &args)
                .map(|_| true)
                .map_err(|e| format!("AHK process spawn error: {}", e))
        }
        
        // CLI command type
        // @TODO: Consider security restrictions
        "cli" => {
            execute_cli(&cmd_config.cli_cmd, &cmd_config.cli_args)
                .map(|_| true)
                .map_err(|e| format!("CLI command error: {}", e))
        }
        
        // TERMINATOR command (T1000)
        "terminate" => {
            std::thread::sleep(Duration::from_secs(2));
            std::process::exit(0);
        }
        
        // STOP CHANING
        "stop_chaining" => Ok(false),

        // other
        _ => {
            error!("Command type unknown: {}", cmd_config.cmd_type);
            Err(format!("Command type unknown: {}", cmd_config.cmd_type).into())
        }
    }
}

// look up a command by its ID
pub fn get_command_by_id<'a>(
    commands: &'a [JCommandsList],
    id: &str,
) -> Option<(&'a PathBuf, &'a JCommand)> {
    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            if cmd.id == id {
                return Some((&cmd_list.path, cmd));
            }
        }
    }
    None
}

pub fn list_paths(commands: &[JCommandsList]) -> Vec<&Path> {
    commands.iter().map(|x| x.path.as_path()).collect()
}

#[cfg(feature = "lua")]
fn execute_lua_command(
    cmd_path: &PathBuf,
    cmd_config: &JCommand,
    phrase: Option<&str>,
    slots: Option<&HashMap<String, SlotValue>>
) -> Result<bool, String> {
    // get script path

    let script_name = if cmd_config.script.is_empty() {
        "script.lua"
    } else {
        &cmd_config.script
    };
    
    let script_path = cmd_path.join(script_name);
    
    if !script_path.exists() {
        return Err(format!("Lua script not found: {}", script_path.display()));
    }
    
    // parse sandbox level
    let sandbox = SandboxLevel::from_str(&cmd_config.sandbox);

    // create context
    let context = CommandContext {
        phrase: phrase.unwrap_or("").to_string(),
        command_id: cmd_config.id.clone(),
        command_path: cmd_path.clone(),
        language: i18n::get_language(),
        slots: slots.map(|s| s.clone()),
    };
    
    // get timeout
    let timeout = Duration::from_millis(cmd_config.timeout);
    
    info!("Executing Lua command: {} (sandbox: {:?}, timeout: {:?})", 
          cmd_config.id, sandbox, timeout);
    
    // execute
    match lua::execute(&script_path, context, sandbox, timeout) {
        Ok(result) => {
            info!("Lua command {} completed (chain: {})", cmd_config.id, result.chain);
            Ok(result.chain)
        }
        Err(e) => {
            error!("Lua command {} failed: {}", cmd_config.id, e);
            Err(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const KNOWN_TYPES: [&str; 7] = ["steps", "lua", "ahk", "cli", "voice", "terminate", "stop_chaining"];

    // Every bundled command pack must parse, otherwise it is silently skipped at runtime.
    #[test]
    fn bundled_command_packs_are_valid() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/commands");
        let mut ids = HashSet::new();
        let mut packs = 0;

        for entry in fs::read_dir(&root).expect("resources/commands not found") {
            let dir = entry.unwrap().path();
            if !dir.is_dir() {
                continue;
            }

            assert!(!dir.join("command.yaml").exists(),
                "{}: command.yaml is no longer supported, use command.toml", dir.display());

            let toml_file = dir.join("command.toml");
            let content = fs::read_to_string(&toml_file)
                .unwrap_or_else(|e| panic!("{}: {}", toml_file.display(), e));
            let list: JCommandsList = toml::from_str(&content)
                .unwrap_or_else(|e| panic!("{}: {}", toml_file.display(), e));
            packs += 1;

            for cmd in &list.commands {
                let at = format!("{} [{}]", toml_file.display(), cmd.id);
                assert!(!cmd.id.is_empty(), "{}: empty id", at);
                assert!(ids.insert(cmd.id.clone()), "{}: duplicate id", at);
                assert!(KNOWN_TYPES.contains(&cmd.cmd_type.as_str()), "{}: unknown type {}", at, cmd.cmd_type);
                assert!(cmd.phrases.values().any(|p| !p.is_empty()), "{}: no phrases", at);

                match cmd.cmd_type.as_str() {
                    "lua" => assert!(dir.join(&cmd.script).is_file(), "{}: script {} missing", at, cmd.script),
                    "ahk" => {
                        let exe = dir.join(&cmd.exe_path);
                        assert!(exe.is_file() || exe.with_extension("ahk").is_file(),
                            "{}: neither {} nor its .ahk source exist", at, cmd.exe_path);
                    }
                    "cli" => assert!(!cmd.cli_cmd.is_empty(), "{}: empty cli_cmd", at),
                    "steps" => { steps::parse_blocks(&cmd.steps).unwrap_or_else(|e| panic!("{}: {}", at, e)); }
                    _ => {}
                }
            }
        }

        assert!(packs > 0, "no command packs found");
    }
}
