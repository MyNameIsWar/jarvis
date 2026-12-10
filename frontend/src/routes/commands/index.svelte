<script lang="ts">
    import { onDestroy, onMount } from "svelte"
    import { getCurrentWindow } from "@tauri-apps/api/window"
    import { LogicalSize } from "@tauri-apps/api/dpi"

    import CommandEditor from "@/components/commands/CommandEditor.svelte"
    import {
        listPacks, savePack, deletePack, renamePack, setPackEnabled, runCommand,
        newCommandId, cloneCommand, type JCommand, type PackInfo,
    } from "@/lib/commandsApi"
    import type { Lang } from "@/lib/commandSteps"
    import { currentLanguage, ipcConnected } from "@/stores"
    import { invoke } from "@tauri-apps/api/core"
    import { showInExplorer } from "@/functions"
    import { open as openFileDialog } from "@tauri-apps/plugin-dialog"

    $: lang = ($currentLanguage === "en" ? "en" : "ru") as Lang
    $: tr = (ru: string, en: string) => (lang === "ru" ? ru : en)

    let packs: PackInfo[] = []
    let selectedPack = ""
    let selectedCmd = -1
    let search = ""
    let error = ""
    let status = ""
    let statusTimer: ReturnType<typeof setTimeout> | null = null

    // clipboard for cut/copy/paste between packs
    let clipboard: { command: JCommand; cutFrom: string | null } | null = null

    // editor state: index -1 means a new command
    let editing: { pack: string; index: number; command: JCommand } | null = null

    // pack rename / create inline inputs
    let renaming = ""
    let renameValue = ""
    let creatingPack = false
    let newPackName = ""

    $: pack = packs.find(p => p.name === selectedPack) || null
    $: commands = pack ? pack.commands : []
    $: filtered = commands
        .map((c, i) => ({ c, i }))
        .filter(({ c }) => {
            const q = search.trim().toLowerCase()
            if (!q) return true
            return c.id.toLowerCase().includes(q) ||
                Object.values(c.phrases || {}).flat().some(p => p.toLowerCase().includes(q))
        })

    function flash(msg: string, ms = 3000) {
        status = msg
        if (statusTimer) clearTimeout(statusTimer)
        statusTimer = setTimeout(() => (status = ""), ms)
    }

    async function refresh() {
        try {
            packs = await listPacks()
            error = ""
            if (!packs.some(p => p.name === selectedPack)) selectedPack = packs[0]?.name || ""
        } catch (e) {
            error = String(e)
        }
    }

    async function guard(fn: () => Promise<void>, ok?: string) {
        try {
            await fn()
            error = ""
            if (ok) flash(ok)
        } catch (e) {
            error = String(e)
        }
        await refresh()
    }

    // ### packs
    function selectPack(name: string) {
        selectedPack = name
        selectedCmd = -1
    }

    function togglePack(p: PackInfo) {
        guard(() => setPackEnabled(p.name, !p.enabled))
    }

    function startRename(p: PackInfo) {
        renaming = p.name
        renameValue = p.name
    }

    function finishRename() {
        const from = renaming, to = renameValue.trim()
        renaming = ""
        if (!to || to === from) return
        guard(async () => {
            await renamePack(from, to)
            selectedPack = to
        })
    }

    function createPack() {
        const name = newPackName.trim()
        creatingPack = false
        newPackName = ""
        if (!name) return
        guard(async () => {
            await savePack(name, [])
            selectedPack = name
        }, tr("Пакет создан", "Pack created"))
    }

    function removePack(p: PackInfo) {
        const question = p.bundled
            ? tr(`Сбросить изменения пакета «${p.name}» к исходному?`, `Reset pack “${p.name}” to the original?`)
            : tr(`Удалить пакет «${p.name}» со всеми командами?`, `Delete pack “${p.name}” with all its commands?`)
        if (!confirm(question)) return
        guard(() => deletePack(p.name), p.bundled ? tr("Пакет сброшен", "Pack reset") : tr("Пакет удалён", "Pack deleted"))
    }

    // ### commands
    function writeCommands(packName: string, list: JCommand[], ok?: string) {
        return guard(() => savePack(packName, list), ok)
    }

    function commandsOf(name: string): JCommand[] {
        return packs.find(p => p.name === name)?.commands || []
    }

    function createCommand() {
        if (!pack) return
        editing = {
            pack: pack.name,
            index: -1,
            command: { id: newCommandId(pack.name), type: "steps", phrases: { ru: [], en: [] }, steps: [] },
        }
    }

    function editCommand(i: number) {
        if (!pack) return
        editing = { pack: pack.name, index: i, command: commands[i] }
    }

    function createSimilar(i: number) {
        if (!pack) return
        editing = { pack: pack.name, index: -1, command: cloneCommand(commands[i], pack.name) }
    }

    function deleteCommand(i: number) {
        if (!pack) return
        const c = commands[i]
        if (!confirm(tr(`Удалить команду «${title(c)}»?`, `Delete command “${title(c)}”?`))) return
        writeCommands(pack.name, commands.filter((_, j) => j !== i), tr("Команда удалена", "Command deleted"))
        selectedCmd = -1
    }

    function copyCommand(i: number, cut = false) {
        if (!pack) return
        clipboard = { command: JSON.parse(JSON.stringify(commands[i])), cutFrom: cut ? pack.name : null }
        flash(cut ? tr("Вырезано", "Cut") : tr("Скопировано", "Copied"))
    }

    async function pasteCommand() {
        if (!pack || !clipboard) return
        const target = pack.name
        const { command, cutFrom } = clipboard
        const at = selectedCmd >= 0 ? selectedCmd + 1 : commands.length
        if (cutFrom) {
            // move: remove from the source pack first (by id), then insert here
            if (cutFrom === target) {
                const rest = commands.filter(c => c.id !== command.id)
                const pos = Math.min(at, rest.length)
                await writeCommands(target, [...rest.slice(0, pos), command, ...rest.slice(pos)], tr("Перемещено", "Moved"))
            } else {
                const fromList = commandsOf(cutFrom).filter(c => c.id !== command.id)
                await guard(async () => {
                    await savePack(target, [...commands.slice(0, at), command, ...commands.slice(at)])
                    await savePack(cutFrom, fromList)
                }, tr("Перемещено", "Moved"))
            }
            clipboard = null
        } else {
            const copy = cloneCommand(command, target)
            await writeCommands(target, [...commands.slice(0, at), copy, ...commands.slice(at)], tr("Вставлено", "Pasted"))
        }
        selectedCmd = at
    }

    function runSaved(i: number) {
        if (!pack) return
        const c = commands[i]
        flash(tr("Выполнение через 2 секунды…", "Running in 2 seconds…"))
        setTimeout(() => run(pack!.name, c), 2000)
    }

    function run(packName: string, c: JCommand) {
        if (!runCommand(packName, c)) {
            error = tr(
                "Ассистент не запущен: запустите его на главном экране, чтобы проверять команды.",
                "The assistant is not running: start it on the main page to test commands."
            )
        } else {
            flash(tr("Команда отправлена ассистенту", "Command sent to the assistant"))
        }
    }

    async function onEditorSave(e: CustomEvent<JCommand>) {
        if (!editing) return
        const list = [...commandsOf(editing.pack)]
        const saved = e.detail
        if (editing.index >= 0) list[editing.index] = saved
        else list.push(saved)
        let failed = false
        try {
            await savePack(editing.pack, list)
            error = ""
        } catch (err) {
            failed = true
            error = String(err)
        }
        await refresh()
        if (!failed) {
            selectedPack = editing.pack
            selectedCmd = editing.index >= 0 ? editing.index : list.length - 1
            editing = null
            flash(tr("Сохранено", "Saved"))
        }
    }

    function onEditorRun(e: CustomEvent<JCommand>) {
        if (editing) run(editing.pack, e.detail)
    }

    // ### browser extension (needed for web steps)
    let showExtension = false
    async function openExtensionFolder() {
        try {
            showInExplorer(await invoke<string>("browser_extension_dir"))
        } catch (e) {
            error = String(e)
        }
    }

    async function openCommandsFolder() {
        try {
            await invoke<string>("open_user_commands_dir")
        } catch (e) {
            error = String(e)
        }
    }

    // ### import from Laitis (the user's own Save.json)
    let importing = false
    async function importLaitis() {
        const file = await openFileDialog({
            title: tr("Файл команд Laitis (Save.json)", "Laitis commands file (Save.json)"),
            multiple: false,
            directory: false,
            filters: [{ name: "Save.json", extensions: ["json"] }],
        })
        if (!file || Array.isArray(file)) return
        importing = true
        try {
            const r = await invoke<{ packs: number; commands: number; steps: number; unsupported: number }>("import_laitis", { path: file })
            error = ""
            flash(tr(
                `Импортировано: ${r.packs} пакетов, ${r.commands} команд. Не перенесено действий: ${r.unsupported} (оставлены комментариями)`,
                `Imported ${r.packs} packs, ${r.commands} commands. Actions not converted: ${r.unsupported} (kept as comments)`,
            ), 12000)
        } catch (e) {
            error = String(e)
        }
        importing = false
        await refresh()
    }

    // ### helpers
    function title(c: JCommand): string {
        return c.description || (c.phrases?.[lang] || [])[0] || (c.phrases?.ru || c.phrases?.en || [])[0] || c.id
    }

    function phrasesLine(c: JCommand): string {
        const list = c.phrases?.[lang]?.length ? c.phrases[lang] : Object.values(c.phrases || {}).flat()
        return list.join(" · ")
    }

    function typeLabel(c: JCommand): string {
        if (c.type === "steps") return tr(`${(c.steps || []).length} шаг.`, `${(c.steps || []).length} steps`)
        return c.type
    }

    // ### keyboard on the list: Ctrl+X/C/V, Delete, Enter
    function onKey(e: KeyboardEvent) {
        if (editing || renaming || creatingPack) return
        const tag = (e.target as HTMLElement)?.tagName
        if (tag === "INPUT" || tag === "TEXTAREA") return
        const k = e.key.toLowerCase()
        if (e.ctrlKey && (k === "v" || k === "м")) { e.preventDefault(); pasteCommand(); return }
        if (selectedCmd < 0) return
        if (e.ctrlKey && (k === "c" || k === "с")) { e.preventDefault(); copyCommand(selectedCmd) }
        else if (e.ctrlKey && (k === "x" || k === "ч")) { e.preventDefault(); copyCommand(selectedCmd, true) }
        else if (e.key === "Delete") deleteCommand(selectedCmd)
        else if (e.key === "Enter") editCommand(selectedCmd)
    }

    // ### the builder needs a bigger window than the rest of the app
    const win = getCurrentWindow()
    async function enlarge() {
        try {
            await win.setResizable(true)
            await win.setMinSize(new LogicalSize(900, 600))
            await win.setSize(new LogicalSize(1180, 780))
            await win.center()
        } catch (e) {
            console.warn("window resize failed", e)
        }
    }
    async function restore() {
        try {
            await win.setMinSize(null)
            await win.setSize(new LogicalSize(550, 800))
            await win.setResizable(false)
            await win.center()
        } catch (e) {
            console.warn("window restore failed", e)
        }
    }

    onMount(() => {
        enlarge()
        refresh()
        window.addEventListener("keydown", onKey)
    })
    onDestroy(() => {
        window.removeEventListener("keydown", onKey)
        if (statusTimer) clearTimeout(statusTimer)
        restore()
    })
</script>

<div class="builder">
    {#if error}
        <div class="banner error">
            <span>{error}</span>
            <button class="icon" on:click={() => (error = "")}>✕</button>
        </div>
    {/if}

    {#if editing}
        <div class="editor-head">
            <span class="crumb">{editing.pack} / <b>{editing.index >= 0 ? title(editing.command) : tr("Новая команда", "New command")}</b></span>
            {#if !$ipcConnected}
                <span class="muted">{tr("Ассистент не запущен: проверка команд недоступна", "Assistant is not running: test runs are unavailable")}</span>
            {/if}
        </div>
        <div class="editor-wrap">
            {#key editing}
                <CommandEditor
                    command={editing.command}
                    {lang}
                    packName={editing.pack}
                    on:save={onEditorSave}
                    on:run={onEditorRun}
                    on:cancel={() => (editing = null)}
                />
            {/key}
        </div>
    {:else}
        <div class="columns">
            <!-- PACKS -->
            <aside class="packs">
                <div class="col-head">
                    <h3>{tr("Пакеты", "Packs")}</h3>
                    <button class="icon" title={tr("Новый пакет", "New pack")} on:click={() => (creatingPack = true)}>＋</button>
                </div>
                <ul>
                    {#if creatingPack}
                        <li class="pack-row">
                            <!-- svelte-ignore a11y-autofocus -->
                            <input
                                autofocus
                                bind:value={newPackName}
                                placeholder={tr("Имя пакета", "Pack name")}
                                on:keydown={e => { if (e.key === "Enter") createPack(); if (e.key === "Escape") creatingPack = false }}
                                on:blur={createPack}
                            />
                        </li>
                    {/if}
                    {#each packs as p (p.name)}
                        <li
                            class="pack-row"
                            class:active={p.name === selectedPack}
                            class:disabled={!p.enabled}
                            on:click={() => selectPack(p.name)}
                            on:keydown={e => e.key === "Enter" && selectPack(p.name)}
                            role="option"
                            aria-selected={p.name === selectedPack}
                            tabindex="0"
                        >
                            <input
                                type="checkbox"
                                checked={p.enabled}
                                title={p.enabled ? tr("Выключить пакет", "Disable pack") : tr("Включить пакет", "Enable pack")}
                                on:click|stopPropagation={() => togglePack(p)}
                            />
                            {#if renaming === p.name}
                                <!-- svelte-ignore a11y-autofocus -->
                                <input
                                    class="rename"
                                    autofocus
                                    bind:value={renameValue}
                                    on:click|stopPropagation
                                    on:keydown={e => { if (e.key === "Enter") finishRename(); if (e.key === "Escape") renaming = "" }}
                                    on:blur={finishRename}
                                />
                            {:else}
                                <span class="name" title={p.path}>{p.name}</span>
                                <span class="count">{p.commands.length}</span>
                                {#if p.error}<span class="warn" title={p.error}>!</span>{/if}
                                {#if p.bundled && p.modified}<span class="tag" title={tr("Изменён вами", "Changed by you")}>✎</span>{/if}
                            {/if}
                            <span class="row-actions">
                                {#if !p.bundled}
                                    <button class="icon" title={tr("Переименовать", "Rename")} on:click|stopPropagation={() => startRename(p)}>✎</button>
                                    <button class="icon" title={tr("Удалить", "Delete")} on:click|stopPropagation={() => removePack(p)}>🗑</button>
                                {:else if p.modified}
                                    <button class="icon" title={tr("Сбросить к исходному", "Reset to original")} on:click|stopPropagation={() => removePack(p)}>↺</button>
                                {/if}
                            </span>
                        </li>
                    {/each}
                </ul>
                <button class="ext-toggle" title="%APPDATA%\io.github.mynameiswar.jarvis\commands" on:click={openCommandsFolder}>
                    📁 {tr("Открыть папку команд", "Open commands folder")}
                </button>
                <button class="ext-toggle" disabled={importing} title={tr("Save.json лежит в %LOCALAPPDATA%\\Laitis. Пакеты «Laitis - …» при повторном импорте заменяются.", "Save.json is in %LOCALAPPDATA%\\Laitis. “Laitis - …” packs are replaced when you import again.")} on:click={importLaitis}>
                    📥 {importing ? tr("Импорт…", "Importing…") : tr("Импорт из Laitis", "Import from Laitis")}
                </button>
                <button class="ext-toggle" on:click={() => (showExtension = !showExtension)}>
                    🧩 {tr("Расширение для браузера", "Browser extension")}
                </button>
                {#if showExtension}
                    <div class="ext">
                        <p>{tr("Нужно для веб-действий и условий «Если открыт сайт». Работает в Chrome, Edge, Яндекс Браузере и Opera.", "Needed for web steps and “If website is open”. Works in Chrome, Edge, Yandex Browser and Opera.")}</p>
                        <ol>
                            <li>{tr("Откройте страницу расширений: chrome://extensions или edge://extensions.", "Open chrome://extensions or edge://extensions.")}</li>
                            <li>{tr("Включите «Режим разработчика».", "Turn on “Developer mode”.")}</li>
                            <li>{tr("Нажмите «Загрузить распакованное» и выберите папку browser-extension.", "Click “Load unpacked” and pick the browser-extension folder.")}</li>
                        </ol>
                        <button on:click={openExtensionFolder}>{tr("Показать папку", "Show folder")}</button>
                    </div>
                {/if}
                <p class="hint">
                    {tr(
                        "Встроенные пакеты можно менять: ваша копия сохранится отдельно, исходник можно вернуть кнопкой ↺.",
                        "Built-in packs are editable: your copy is stored separately and ↺ restores the original."
                    )}
                </p>
            </aside>

            <!-- COMMANDS -->
            <section class="commands">
                <div class="col-head">
                    <h3>{pack ? pack.name : tr("Команды", "Commands")}</h3>
                    <input class="search" bind:value={search} placeholder={tr("Поиск по фразам", "Search phrases")} />
                    <button class="primary" disabled={!pack} on:click={createCommand}>＋ {tr("Команда", "Command")}</button>
                    <button disabled={!pack || !clipboard} title="Ctrl+V" on:click={pasteCommand}>{tr("Вставить", "Paste")}</button>
                </div>

                {#if pack?.error}
                    <div class="banner error">{pack.error}</div>
                {/if}

                {#if !pack}
                    <p class="empty">{tr("Создайте пакет слева.", "Create a pack on the left.")}</p>
                {:else if commands.length === 0}
                    <p class="empty">{tr("В пакете пока нет команд.", "The pack has no commands yet.")}</p>
                {:else}
                    <ul class="cmd-list">
                        {#each filtered as { c, i } (c.id + i)}
                            <li
                                class:active={i === selectedCmd}
                                class:cut={clipboard?.cutFrom === pack.name && clipboard.command.id === c.id}
                                on:click={() => (selectedCmd = i)}
                                on:dblclick={() => editCommand(i)}
                                on:keydown={e => e.key === "Enter" && editCommand(i)}
                                role="option"
                                aria-selected={i === selectedCmd}
                                tabindex="0"
                            >
                                <div class="cmd-main">
                                    <div class="cmd-title">{title(c)} <span class="type">{typeLabel(c)}</span></div>
                                    <div class="cmd-phrases">{phrasesLine(c)}</div>
                                </div>
                                <div class="row-actions">
                                    <button class="icon" title={tr("Изменить (Enter)", "Edit (Enter)")} on:click|stopPropagation={() => editCommand(i)}>✎</button>
                                    <button class="icon" title={tr("Создать похожую", "Create similar")} on:click|stopPropagation={() => createSimilar(i)}>⧉</button>
                                    <button class="icon" title={tr("Вырезать (Ctrl+X)", "Cut (Ctrl+X)")} on:click|stopPropagation={() => copyCommand(i, true)}>✂</button>
                                    <button class="icon" title={tr("Копировать (Ctrl+C)", "Copy (Ctrl+C)")} on:click|stopPropagation={() => copyCommand(i)}>⎘</button>
                                    <button class="icon" title={tr("Выполнить через 2 секунды", "Run in 2 seconds")} on:click|stopPropagation={() => runSaved(i)}>▷</button>
                                    <button class="icon" title={tr("Удалить (Delete)", "Delete (Delete)")} on:click|stopPropagation={() => deleteCommand(i)}>🗑</button>
                                </div>
                            </li>
                        {/each}
                    </ul>
                {/if}
            </section>
        </div>
    {/if}

    {#if status}
        <div class="status">{status}</div>
    {/if}
</div>

<style lang="scss">
    $accent: #52fefe;
    $line: rgba(255, 255, 255, 0.08);

    .builder {
        display: flex;
        flex-direction: column;
        height: calc(100vh - 110px);
        min-height: 0;
        padding-bottom: 12px;
        position: relative;
    }

    .columns {
        display: grid;
        grid-template-columns: 260px 1fr;
        gap: 16px;
        flex: 1;
        min-height: 0;
    }

    aside, section {
        display: flex;
        flex-direction: column;
        min-height: 0;
        background: rgba(255, 255, 255, 0.02);
        border: 1px solid $line;
        border-radius: 6px;
        padding: 10px 12px;
    }

    .col-head {
        display: flex;
        align-items: center;
        gap: 8px;
        margin-bottom: 8px;
        h3 {
            margin: 0;
            font-size: 15px;
            flex: 1;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }
    }

    ul {
        list-style: none;
        margin: 0;
        padding: 0;
        overflow: auto;
        flex: 1;
        min-height: 0;
    }

    .pack-row {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 6px 6px;
        border-radius: 4px;
        cursor: pointer;
        .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .count { opacity: 0.5; font-size: 12px; }
        .warn { color: #ff6b6b; font-weight: bold; }
        .tag { opacity: 0.6; font-size: 12px; }
        .rename { flex: 1; }
        &.disabled .name { opacity: 0.45; text-decoration: line-through; }
    }

    .pack-row:hover, .cmd-list li:hover { background: rgba(255, 255, 255, 0.04); }
    .pack-row.active, .cmd-list li.active { background: rgba(82, 254, 254, 0.1); }

    .row-actions {
        display: flex;
        gap: 2px;
        opacity: 0;
        transition: opacity 0.1s;
    }
    li:hover .row-actions, li.active .row-actions { opacity: 1; }

    .cmd-list li {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 7px 8px;
        border-radius: 4px;
        border-bottom: 1px solid $line;
        cursor: pointer;
        &.cut { opacity: 0.45; }
    }
    .cmd-main { flex: 1; min-width: 0; }
    .cmd-title {
        font-weight: 500;
        .type { font-size: 11px; opacity: 0.5; margin-left: 6px; font-weight: normal; }
    }
    .cmd-phrases {
        font-size: 12px;
        opacity: 0.6;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    input {
        background: rgba(0, 0, 0, 0.25);
        border: 1px solid $line;
        color: inherit;
        border-radius: 4px;
        padding: 4px 8px;
        font: inherit;
        min-width: 0;
        &:focus { outline: none; border-color: $accent; }
    }
    input[type="checkbox"] { accent-color: $accent; cursor: pointer; }
    .search { width: 200px; }

    button {
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid $line;
        color: inherit;
        border-radius: 4px;
        padding: 4px 10px;
        cursor: pointer;
        font: inherit;
        white-space: nowrap;
        &:hover:not(:disabled) { border-color: $accent; }
        &:disabled { opacity: 0.4; cursor: default; }
        &.primary { background: rgba(82, 254, 254, 0.15); border-color: rgba(82, 254, 254, 0.4); }
        &.icon { padding: 2px 6px; background: none; border-color: transparent; }
        &.icon:hover { border-color: $line; }
    }

    .ext-toggle { margin-top: 8px; text-align: left; }
    .ext {
        font-size: 12px;
        margin-top: 6px;
        padding: 8px;
        border: 1px solid $line;
        border-radius: 4px;
        p { margin: 0 0 6px; opacity: 0.8; }
        ol { margin: 0 0 8px; padding-left: 18px; opacity: 0.8; }
    }

    .hint, .empty, .muted { font-size: 12px; opacity: 0.55; }
    .empty { text-align: center; margin-top: 40px; }

    .banner {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
        padding: 6px 10px;
        border-radius: 4px;
        margin-bottom: 8px;
        font-size: 13px;
        white-space: pre-wrap;
        &.error { background: rgba(255, 80, 80, 0.12); border: 1px solid rgba(255, 80, 80, 0.4); }
    }

    .editor-head {
        display: flex;
        justify-content: space-between;
        margin-bottom: 8px;
        .crumb { opacity: 0.8; }
    }
    .editor-wrap { flex: 1; min-height: 0; }

    .status {
        position: absolute;
        right: 12px;
        bottom: 20px;
        background: rgba(20, 30, 40, 0.95);
        border: 1px solid rgba(82, 254, 254, 0.4);
        border-radius: 4px;
        padding: 6px 12px;
        font-size: 13px;
    }
</style>
