# JARVIS Voice Assistant

![We are NOT limited by the technology of our time!](poster.jpg)

`Jarvis` is an offline voice assistant for **Windows**, written in Rust. Speech recognition, wake-word detection and intent recognition all run locally: no cloud, no data collection.

This is a community-maintained continuation of [Priler/jarvis](https://github.com/Priler/jarvis) by Abraham Tugalov.

Supported languages: **Russian** and **English**.

## Install

Download `Jarvis_<version>_x64-setup.exe` from [Releases](../../releases) and run it. The installer contains everything: speech models, voice packs and commands.

Then start **Jarvis** from the Start menu: the assistant starts by itself. If it cannot start (no microphone, missing model, etc.), the reason is shown on the main page.

Some commands (volume, windows, Steam) are AutoHotkey scripts. They are compiled into the installer, nothing extra is needed.


### Quick updates

Every CI run also publishes `jarvis-patch` (about 25 MB instead of ~190 MB): both executables, the built-in command packs and the browser extension. Unzip it and run `update.cmd`; it closes Jarvis, copies the files over the installed version and starts it again. Your own commands in `%APPDATA%` are not touched. Models, sounds and DLLs only change with the full installer.

Jarvis can also update itself: on start it checks the latest published GitHub release and shows a button next to the version. It downloads `Jarvis-patch.zip` from the release and runs its `update.cmd`. If the release notes contain `[installer]`, it downloads the full installer instead (use that when models, sounds or DLLs changed). To release, push a tag like `v0.3.1` on master: CI sets that version in the build, makes the installer and the patch and publishes the release with both files.

### Browser extension

The extension in `resources/browser-extension` talks to Jarvis through native messaging: the browser starts `jarvis-app.exe` as a small relay, which Jarvis registers for Chrome, Edge, Yandex Browser and Opera on every start. If that is not available it falls back to the local WebSocket `ws://127.0.0.1:9713`. The manifest has a fixed `key`, so the unpacked extension always gets the ID `hcgcghngomiecoepfldffimhjloflpbh`.

## How it works

| Part | What it does | Technology |
|---|---|---|
| `jarvis-app` | The assistant itself, runs in the tray | Rust |
| `jarvis-gui` | Settings and status window | Tauri 2 + Svelte |
| `jarvis-core` | Shared logic | Rust |
| `jarvis-cli` | Console tool for testing commands | Rust |

Pipeline: microphone (PvRecorder) → noise suppression and VAD → wake word (Vosk / Rustpotter) → speech-to-text ([Vosk](https://alphacephei.com/vosk/)) → intent recognition (intent-classifier, optional MiniLM embeddings via ONNX Runtime) → command (Lua, AutoHotkey or shell).

The GUI and the assistant talk over a local WebSocket (port 9712).

## Commands

Each folder in `resources/commands` is a command pack with a `command.toml`:

```toml
[[commands]]
id = "calculator_open"
type = "cli"            # lua | ahk | cli | voice | terminate | stop_chaining
cli_cmd = "calc"
sounds.ru = ["ok1", "ok2"]
phrases.ru = ["открой калькулятор", "запусти калькулятор"]
phrases.en = ["open calculator", "launch calculator"]
```

Lua commands (`type = "lua"`, `script = "script.lua"`) get the `jarvis.*` API: audio, state, HTTP, notifications, clipboard. See `resources/commands/weather` for an example.

Builder commands (`type = "steps"`) are a list of steps with conditions, loops and variables. `{name}` in a phrase captures that part of what was said, and `{name}` in a step inserts it:

```toml
[[commands]]
id = "open_notepad"
type = "steps"
phrases.ru = ["открой блокнот"]
steps = [
    { do = "if_app_running", apps = ["notepad.exe"] },
        { do = "show_window", process = "notepad.exe" },
    { do = "else" },
        { do = "open", target = "notepad" },
    { do = "end" },
]
```

See `resources/commands/examples` and `crates/jarvis-core/src/commands/steps.rs` for all steps. Packs edited in the app are saved to `%APPDATA%\io.github.mynameiswar.jarvis\commands` and replace the bundled pack with the same folder name.

Interactive steps: `wait_phrase` saves the next thing you say (no wake word needed), `aim_cursor` shows a numbered 3×3 grid and zooms in as you say digits, `hover_element` finds a button or menu item in the active window by its name (Windows UI Automation).

### Browser extension

Web steps (`web_click`, `web_js`, `web_get_text`, `if_site_open`, …) act on the active tab through a small extension that talks to the assistant on `ws://127.0.0.1:9713` and nowhere else. It works in Chrome, Edge, Yandex Browser and Opera:

1. Open `chrome://extensions` (or `edge://extensions`) and turn on Developer mode.
2. Click "Load unpacked" and pick `resources\browser-extension` in the install folder (the Commands page has a "Show folder" button).

`web_fetch_text` downloads a page without a browser and does not need the extension.

`cargo test -p jarvis-core --no-default-features --features steps --lib` checks that every bundled pack is valid.

## AI answers

With an OpenAI key in Settings → Neural networks, phrases that match no command go to ChatGPT (`gpt-5.4-mini` by default) and the answer is read aloud with the Windows voice; the last answer is also shown on the main page. Follow-up questions within 5 minutes keep the context. Any OpenAI-compatible server works: set the server URL to Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`) or OpenRouter, and the model name it expects; local servers need no key.

Conversation mode: say "Джарвис, давай поговорим" ("Jarvis, let's talk") and Jarvis keeps listening without the wake word. Commands still work; other phrases go to the AI. Say "хватит" or "режим команд" ("enough", "command mode") to stop; two minutes of silence also ends it.

The builder's `ask_ai` step sends any text (with `{variables}`) and saves the answer, optionally reading it aloud.

## Build from source

Requirements:

- Windows 10/11 x64
- [Rust](https://rustup.rs/) (the exact version is pinned in `rust-toolchain.toml` and installed automatically)
- [Node.js](https://nodejs.org/) 22+
- Visual Studio Build Tools with the "Desktop development with C++" workload
- [Git LFS](https://git-lfs.com/) (for the ONNX models)

Build the installer:

```powershell
git clone https://github.com/MyNameIsWar/jarvis
cd jarvis
powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
```

The installer appears in `target\release\bundle\nsis\`.

For development:

```powershell
cd frontend; npm ci; npm run build; cd ..
cargo build                      # all crates
python post_build.py --sync      # copy resources and DLLs next to the binaries
target\debug\jarvis-app.exe      # assistant
target\debug\jarvis-gui.exe      # GUI
```

Every push and pull request is built on Windows by GitHub Actions. Pushing a `v*` tag builds the installer and creates a draft release.

## License

[Attribution-NonCommercial-ShareAlike 4.0 International](https://creativecommons.org/licenses/by-nc-sa/4.0/), see `LICENSE.txt`. Original author: Abraham Tugalov.
