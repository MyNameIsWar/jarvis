import { invoke } from "@tauri-apps/api/core"
import { get } from "svelte/store"
import { ipcConnected, reloadCommands, sendAction } from "./ipc"

export interface JCommand {
    id: string
    type: string
    description?: string
    phrases: Record<string, string[]>
    sounds?: Record<string, string[]>
    steps?: Record<string, any>[]
    [key: string]: any
}

export interface PackInfo {
    name: string
    path: string
    bundled: boolean
    modified: boolean
    enabled: boolean
    commands: JCommand[]
    error: string | null
}

export const listPacks = () => invoke<PackInfo[]>("list_command_packs")

export async function savePack(name: string, commands: JCommand[]) {
    await invoke("save_command_pack", { name, commands })
    notifyAssistant()
}

export async function deletePack(name: string) {
    await invoke("delete_command_pack", { name })
    notifyAssistant()
}

export async function renamePack(oldName: string, newName: string) {
    await invoke("rename_command_pack", { oldName, newName })
    notifyAssistant()
}

export async function setPackEnabled(name: string, enabled: boolean) {
    await invoke("set_command_pack_enabled", { name, enabled })
    notifyAssistant()
}

export const validateSteps = (command: JCommand) => invoke("validate_command_steps", { command })

/** Ask the running assistant to re-read commands (no-op when it is not running). */
function notifyAssistant() {
    if (get(ipcConnected)) reloadCommands()
}

/** Run a command in the assistant without saving it. Returns false when the assistant is not connected. */
export function runCommand(pack: string, command: JCommand): boolean {
    if (!get(ipcConnected)) return false
    sendAction("run_command", { pack, command })
    return true
}

export function newCommandId(pack: string): string {
    const slug = pack.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_|_$/g, "") || "cmd"
    return `${slug}_${Date.now().toString(36)}`
}

/** Deep copy with a fresh id (for “create similar” and paste). */
export function cloneCommand(cmd: JCommand, pack: string): JCommand {
    const copy = JSON.parse(JSON.stringify(cmd)) as JCommand
    copy.id = newCommandId(pack)
    return copy
}
