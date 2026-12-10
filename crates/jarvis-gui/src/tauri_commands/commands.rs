use jarvis_core::commands::{self, JCommand, PackInfo};

#[tauri::command]
pub fn get_commands_count() -> usize {
    commands::parse_commands()
        .map(|packs| packs.iter().map(|p| p.commands.len()).sum())
        .unwrap_or(0)
}

#[tauri::command]
pub fn get_commands_list() -> Vec<JCommand> {
    commands::parse_commands()
        .map(|packs| packs.into_iter().flat_map(|p| p.commands).collect())
        .unwrap_or_default()
}

// ### COMMAND BUILDER

/// All packs, including disabled ones and packs that failed to parse.
#[tauri::command]
pub fn list_command_packs() -> Vec<PackInfo> {
    commands::scan_packs()
}

/// Write a pack to the user commands folder. Validates step blocks.
#[tauri::command]
pub fn save_command_pack(name: String, commands: Vec<JCommand>) -> Result<(), String> {
    commands::save_pack(&name, &commands).map(|_| ())
}

/// Delete a user pack, or restore an edited bundled pack to its original.
#[tauri::command]
pub fn delete_command_pack(name: String) -> Result<(), String> {
    commands::delete_user_pack(&name)
}

#[tauri::command]
pub fn rename_command_pack(old_name: String, new_name: String) -> Result<(), String> {
    commands::rename_user_pack(&old_name, &new_name)
}

#[tauri::command]
pub fn set_command_pack_enabled(name: String, enabled: bool) -> Result<(), String> {
    commands::set_pack_enabled(&name, enabled)
}

/// Check a step list without saving (for live validation in the editor).
#[tauri::command]
pub fn validate_command_steps(command: JCommand) -> Result<(), String> {
    commands::steps::parse_blocks(&command.steps).map(|_| ())
}

/// Folder of the browser extension shipped with the app (for "Load unpacked").
#[tauri::command]
pub fn browser_extension_dir() -> Result<String, String> {
    let dir = commands::bundled_dir()
        .parent()
        .map(|p| p.join("browser-extension"))
        .ok_or("resources folder not found")?;
    if !dir.is_dir() {
        return Err(format!("{} not found", dir.display()));
    }
    Ok(dir.display().to_string())
}

/// A command as TOML text (for the code view in the builder).
#[tauri::command]
pub fn command_to_toml(command: JCommand) -> Result<String, String> {
    let list = commands::JCommandsList { path: Default::default(), commands: vec![command] };
    toml::to_string(&list).map_err(|e| e.to_string())
}

/// Parse a command edited as TOML. Exactly one `[[commands]]` entry is expected.
#[tauri::command]
pub fn command_from_toml(text: String) -> Result<JCommand, String> {
    let list: commands::JCommandsList = toml::from_str(&text).map_err(|e| e.to_string())?;
    let mut cmds = list.commands;
    if cmds.len() != 1 {
        return Err(format!("expected one [[commands]] entry, found {}", cmds.len()));
    }
    let cmd = cmds.remove(0);
    if cmd.id.trim().is_empty() {
        return Err("`id` is empty".into());
    }
    if cmd.cmd_type == "steps" {
        commands::steps::parse_blocks(&cmd.steps)?;
    }
    Ok(cmd)
}

#[tauri::command]
pub fn read_pack_file(pack: String, file: String) -> Result<String, String> {
    commands::read_pack_file(&pack, &file)
}

#[tauri::command]
pub fn write_pack_file(pack: String, file: String, text: String) -> Result<(), String> {
    commands::write_pack_file(&pack, &file, &text).map(|_| ())
}

/// Import the user's Laitis Save.json as "Laitis - ..." packs.
#[tauri::command]
pub fn import_laitis(path: String) -> Result<commands::laitis::ImportStats, String> {
    commands::import_laitis(std::path::Path::new(&path))
}

/// Open the folder with the user's command packs in Explorer (created if missing).
#[tauri::command]
pub fn open_user_commands_dir() -> Result<String, String> {
    let dir = commands::user_dir().ok_or("config directory is not initialized")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(dir.display().to_string())
}
