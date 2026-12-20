# Changelog

## Unreleased

- **Conversation mode**: "Джарвис, давай поговорим" ("let's talk") keeps listening without the wake word; phrases that match a command run it, the rest go to the AI (even with "Answer with AI" off). "Хватит", "режим команд" ("enough", "command mode") or two minutes of silence switch back. Needs a configured AI service.
- **Microphone sensitivity** slider in Settings → Devices (25–400%), applied live.
- **Activation hotkey** (optional, off by default): starts listening without the wake word and stops a reply being read aloud. The combination is recorded by pressing it in Settings → Devices.
- **Tray "Settings"** opens the settings page, not just the main window.
- **Phrase synonyms**: "открой ютуб" also matches "включи / запусти / вруби ютуб" and so on (built-in Russian and English groups). Phrases accept alternatives "(открой|покажи) ютуб" and optional words "открой [мне] ютуб"; a phrase starting with "=" is used as written. Own groups go to `commands/synonyms.toml` in the config folder and apply without a restart.
- **Numbers by voice**: phrase variables get digits instead of words ("третью" → 3, "двадцать пять" → 25); the words stay in `{имя_текст}`. Works for Russian and English, cardinals and ordinals.
- **Interrupt a reply**: saying the wake word while Jarvis reads an answer aloud stops it and listens for a new command.
- **Clock pack**: time, date, timers ("поставь таймер на пять минут"), alarms ("разбуди меня в семь утра", "половина восьмого"), reminders ("напомни через 10 минут выключить чайник"), stopwatch. New builder step "Время, таймер, будильник". Timers live while the assistant runs.
- **Greeting by time of day** for voices without recorded morning/day/evening/night greetings (a spoken line; lines can be set in voice.toml as `greet_say_morning` etc.).
- **AI service presets**: OpenRouter (default, free models), Polza AI (works from Russia), OpenAI, Ollama, LM Studio.
- **Restart button** next to the log button; the GUI no longer mistakes the browser extension's relay process for a running assistant.
- Settings show the speech engine choice with GigaAM marked as coming.
- New builder steps: **Wait for text in window** (waits until a button or label with the text appears in a program's window, stops the command if it does not) and the condition **If window shows text**. Both use Windows UI Automation.
- **Show window** now finds the program's main window more reliably and is allowed to take the focus from another app.

## 0.3.0

Everything below arrived in one squashed commit, "Сборка на Windows с чистого клона + CI (#1)" (PRs #1–#9).

### Windows build and installer
- Builds from a clean clone on Windows; CI builds and tests every push.
- NSIS installer (Russian and English) with a "Delete user commands" box in the uninstaller.
- Quick patch (`Jarvis-patch.zip`, about 40 MB instead of ~200 MB) with `update.cmd`.
- Jarvis updates itself: it checks the latest GitHub release and installs the patch, or the full installer when the release notes say `[installer]`. A `v1.2.3` tag builds and publishes a release with that version.
- PvRecorder DLL loading fixed; Ukrainian removed (Russian and English only).

### Command builder
- Visual builder for commands: conditions (active/running program, open site, selected text, variables), loops, random, actions (open, close, show window, HTTP, .bat, say, play sound, run another phrase), utilities (wait, wait for a phrase, schedule, variables, notifications, ask AI), input (keys, recorded shortcuts, mouse, scroll, typing, cursor grid, hover over element) and web steps through the browser extension.
- Packs: create, rename, enable/disable, cut/copy/paste commands; a code view for command.toml and scripts; user packs live in `%APPDATA%\io.github.mynameiswar.jarvis\commands`.
- Import from a Laitis `Save.json`.
- Keys are sent as virtual keys, so shortcuts work in any keyboard layout; steps can be reordered by dragging.

### Browser extension
- Chrome, Edge, Yandex Browser and Opera; talks to Jarvis through native messaging, with a local WebSocket as a fallback.

### AI
- When no command matches, Jarvis asks ChatGPT (or any OpenAI-compatible server, such as Ollama or LM Studio) and reads the answer aloud.

### Interface
- Starts the assistant by itself; the reactor follows the Windows accent color; the window fits the screen height; a 📜 button opens the live log; the assistant itself runs without a console window.
