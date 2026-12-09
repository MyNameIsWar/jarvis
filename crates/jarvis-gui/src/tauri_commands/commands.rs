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
