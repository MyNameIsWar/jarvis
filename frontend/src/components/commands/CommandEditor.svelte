<script lang="ts">
    import { createEventDispatcher, onDestroy, onMount } from "svelte"
    import {
        GROUPS, STEP_BY_DO, stepsOf, newStep, indentLevels, blockProblem,
        type GroupId, type Lang, type StepDef, keyName, modifierName, comboOf } from "@/lib/commandSteps"
    import type { JCommand } from "@/lib/commandsApi"
    import { invoke } from "@tauri-apps/api/core"

    export let command: JCommand
    export let lang: Lang = "ru"
    export let packName = ""

    const dispatch = createEventDispatcher<{ save: JCommand; cancel: void; run: JCommand }>()

    const tr = (ru: string, en: string) => (lang === "ru" ? ru : en)
    const LANGS: Lang[] = ["ru", "en"]

    // work on a copy; non-"steps" commands keep their action and only phrases are editable
    let draft: JCommand = JSON.parse(JSON.stringify(command))
    if (!draft.phrases) draft.phrases = {}
    if (!draft.phrases.ru) draft.phrases.ru = []
    if (!draft.phrases.en) draft.phrases.en = []
    let isSteps = !draft.type || draft.type === "steps"
    if (isSteps) {
        draft.type = "steps"
        if (!draft.steps) draft.steps = []
    }

    // ### code view: the command as TOML, and the script of lua/ahk commands
    let codeMode = !isSteps
    let codeTab: "script" | "toml" = "toml"
    let tomlText = ""
    let tomlDirty = false
    let codeError = ""
    let scriptText = ""
    let scriptLoaded = ""
    let scriptStatus = ""

    $: scriptFile = draft.type === "lua"
        ? (draft.script || "script.lua")
        : draft.type === "ahk" && draft.exe_path
            ? draft.exe_path.replace(/\.exe$/i, "") + ".ahk"
            : ""
    $: convertible = ["cli", "ahk", "voice"].includes(draft.type)

    async function openCode() {
        codeError = ""
        try {
            tomlText = await invoke<string>("command_to_toml", { command: normalized() })
            tomlDirty = false
        } catch (e) {
            codeError = String(e)
        }
        if (scriptFile && packName) {
            try {
                scriptText = await invoke<string>("read_pack_file", { pack: packName, file: scriptFile })
                scriptLoaded = scriptText
            } catch (e) {
                codeError = String(e)
            }
        }
        if (scriptFile) codeTab = "script"
        codeMode = true
    }

    async function closeCode() {
        if (tomlDirty && !(await applyToml())) return
        codeMode = false
    }

    async function applyToml(): Promise<boolean> {
        try {
            const parsed = await invoke<JCommand>("command_from_toml", { text: tomlText })
            if (!parsed.phrases) parsed.phrases = {}
            for (const l of LANGS) if (!parsed.phrases[l]) parsed.phrases[l] = []
            isSteps = parsed.type === "steps"
            if (isSteps && !parsed.steps) parsed.steps = []
            draft = parsed
            tomlDirty = false
            codeError = ""
            return true
        } catch (e) {
            codeError = String(e)
            return false
        }
    }

    async function saveScript() {
        try {
            await invoke("write_pack_file", { pack: packName, file: scriptFile, text: scriptText })
            scriptLoaded = scriptText
            scriptStatus = tr("Скрипт сохранён", "Script saved")
            setTimeout(() => (scriptStatus = ""), 3000)
            codeError = ""
        } catch (e) {
            codeError = String(e)
        }
    }

    /** Turn a hand-written cli/ahk/voice command into builder steps with the same effect. */
    function convertToSteps() {
        const steps: Record<string, any>[] = []
        if (draft.type === "cli") {
            const line = [draft.cli_cmd, ...(draft.cli_args || [])].filter(Boolean).join(" ")
            steps.push({ do: "bat", script: line, wait: false })
        } else if (draft.type === "ahk") {
            steps.push({ do: "comment", text: tr(`Скрипт AutoHotkey: ${scriptFile}`, `AutoHotkey script: ${scriptFile}`) })
            steps.push({ do: "open", target: draft.exe_path, args: draft.exe_args || [] })
        }
        for (const key of ["exe_path", "exe_args", "cli_cmd", "cli_args"]) delete draft[key]
        draft.type = "steps"
        draft.steps = steps
        isSteps = true
        codeMode = false
    }

    let phraseLang: Lang = lang
    let newPhrase = ""
    let openMenu: GroupId | null = null
    let help: StepDef | null = null
    let selectedStep = -1
    let runCountdown = 0
    let countdownTimer: ReturnType<typeof setInterval> | null = null

    $: steps = draft.steps || []
    $: levels = indentLevels(steps)
    $: problem = isSteps ? blockProblem(steps, lang) : null
    $: phrases = draft.phrases[phraseLang] || []

    function addPhrase() {
        const p = newPhrase.trim()
        if (!p) return
        draft.phrases[phraseLang] = [...phrases, p]
        newPhrase = ""
    }

    function removePhrase(i: number) {
        draft.phrases[phraseLang] = phrases.filter((_, j) => j !== i)
    }

    function updatePhrase(i: number, value: string) {
        draft.phrases[phraseLang] = phrases.map((p, j) => (j === i ? value : p))
    }

    /** Placeholders used in phrases, offered as {chips} for step fields. */
    $: placeholders = Array.from(new Set(
        Object.values(draft.phrases).flat().flatMap(p => Array.from(p.matchAll(/\{([^}]+)\}/g)).map(m => m[1].trim()))
    ))

    function addStep(def: StepDef) {
        const s = newStep(def)
        const at = selectedStep >= 0 ? selectedStep + 1 : steps.length
        const insert = def.block ? [s, { do: "end" }] : [s]
        draft.steps = [...steps.slice(0, at), ...insert, ...steps.slice(at)]
        selectedStep = at
        openMenu = null
    }

    function removeStep(i: number) {
        draft.steps = steps.filter((_, j) => j !== i)
        if (selectedStep >= steps.length) selectedStep = steps.length - 1
    }

    function moveStep(i: number, dir: -1 | 1) {
        const j = i + dir
        if (j < 0 || j >= steps.length) return
        const copy = [...steps]
        ;[copy[i], copy[j]] = [copy[j], copy[i]]
        draft.steps = copy
        selectedStep = j
    }

    function setField(i: number, key: string, value: any) {
        draft.steps = steps.map((s, j) => (j === i ? { ...s, [key]: value } : s))
    }

    function insertPlaceholder(i: number, key: string, name: string) {
        const cur = steps[i][key] ?? ""
        setField(i, key, `${cur}{${name}}`)
    }

    // ### recording a key combination by pressing it
    let recording: { step: number; key: string } | null = null
    let recordedMods = ""
    function startRecording(i: number, key: string) {
        recording = recording && recording.step === i ? null : { step: i, key }
        recordedMods = ""
    }
    function onRecordKeyDown(e: KeyboardEvent) {
        if (!recording) return
        e.preventDefault()
        e.stopPropagation()
        const main = keyName(e.code)
        if (main) {
            setField(recording.step, recording.key, comboOf(e, main))
            recording = null
        } else if (modifierName(e.code)) {
            // remember modifiers in case only they are pressed (e.g. just "alt")
            recordedMods = comboOf(e, "")
        }
    }
    function onRecordKeyUp(e: KeyboardEvent) {
        if (!recording) return
        e.preventDefault()
        // PrintScreen only sends keyup; a lone modifier is finished when it is released
        if (e.code === "PrintScreen") {
            setField(recording.step, recording.key, comboOf(e, "printscreen"))
            recording = null
        } else if (modifierName(e.code) && recordedMods) {
            setField(recording.step, recording.key, recordedMods)
            recording = null
        }
    }

    // ### drag & drop reordering
    // (needs "dragDropEnabled": false in tauri.conf.json, otherwise WebView2 swallows the events)
    let dragFrom = -1
    let dragOver = -1
    function onDragStart(e: DragEvent, i: number) {
        dragFrom = i
        if (e.dataTransfer) {
            e.dataTransfer.effectAllowed = "move"
            e.dataTransfer.setData("text/plain", String(i))
        }
    }
    function onDrop(i: number) {
        dragOver = -1
        if (dragFrom < 0 || dragFrom === i) return
        const copy = [...steps]
        const [moved] = copy.splice(dragFrom, 1)
        copy.splice(i, 0, moved)
        draft.steps = copy
        selectedStep = i
        dragFrom = -1
    }

    /** Clean values before they reach Rust (numbers, empty optional fields). */
    function normalized(): JCommand {
        const out: JCommand = JSON.parse(JSON.stringify(draft))
        for (const l of Object.keys(out.phrases)) {
            out.phrases[l] = out.phrases[l].map(p => p.trim()).filter(Boolean)
            if (out.phrases[l].length === 0) delete out.phrases[l]
        }
        if (out.steps) {
            out.steps = out.steps.map(s => {
                const def = STEP_BY_DO[s.do]
                const clean: Record<string, any> = { do: s.do }
                for (const fl of def?.fields ?? []) {
                    let v = s[fl.key]
                    if (fl.type === "number") v = Number(v) || 0
                    if (fl.type === "bool") v = !!v
                    if (fl.type === "list") v = Array.isArray(v) ? v.filter(Boolean) : []
                    if (fl.type === "optbool" && (v === undefined || v === null || v === "")) continue
                    if (fl.type === "optbool") v = v === true || v === "true"
                    clean[fl.key] = v ?? ""
                }
                return clean
            })
        }
        return out
    }

    // a phrase typed but not yet added with Enter/＋ counts too
    $: hasPhrases = newPhrase.trim() !== "" || Object.values(draft.phrases).some(list => list.some(p => p.trim()))
    $: canSave = hasPhrases && !problem
    $: saveHint = !hasPhrases
        ? tr("Добавьте хотя бы одну фразу", "Add at least one phrase")
        : problem
            ? problem
            : tr("Сохранить (Ctrl+S)", "Save (Ctrl+S)")

    async function save() {
        if (newPhrase.trim()) addPhrase()
        if (codeMode && tomlDirty && !(await applyToml())) return
        if (codeMode && scriptFile && scriptText !== scriptLoaded) await saveScript()
        if (canSave) dispatch("save", normalized())
    }

    function runSoon() {
        if (runCountdown > 0) return
        runCountdown = 2
        countdownTimer = setInterval(() => {
            runCountdown--
            if (runCountdown <= 0) {
                clearInterval(countdownTimer!)
                countdownTimer = null
                dispatch("run", normalized())
            }
        }, 1000)
    }

    // ### "exit without saving" is a hold-to-confirm button
    let holdProgress = 0
    let holdTimer: ReturnType<typeof setInterval> | null = null
    function holdStart() {
        holdProgress = 0
        holdTimer = setInterval(() => {
            holdProgress += 10
            if (holdProgress >= 100) {
                holdEnd()
                dispatch("cancel")
            }
        }, 80)
    }
    function holdEnd() {
        if (holdTimer) clearInterval(holdTimer)
        holdTimer = null
        holdProgress = 0
    }

    // ### keyboard: Ctrl+1..5 opens a menu, then Ctrl+1..9/0 picks an item; Ctrl+S saves
    function onKey(e: KeyboardEvent) {
        if (!e.ctrlKey) {
            if (e.key === "Escape") { openMenu = null; help = null }
            return
        }
        if (e.key.toLowerCase() === "s" || e.key.toLowerCase() === "ы") {
            e.preventDefault()
            save()
            return
        }
        const n = e.key === "0" ? 10 : parseInt(e.key, 10)
        if (!n) return
        e.preventDefault()
        if (openMenu && isSteps) {
            const def = stepsOf(openMenu)[n - 1]
            if (def) addStep(def)
        } else if (n <= GROUPS.length && isSteps) {
            openMenu = GROUPS[n - 1].id
        }
    }

    function closeMenus(e: MouseEvent) {
        if (!(e.target as HTMLElement).closest(".step-menu, .group-btn")) openMenu = null
    }

    onMount(() => window.addEventListener("keydown", onKey))
    onDestroy(() => {
        window.removeEventListener("keydown", onKey)
        if (countdownTimer) clearInterval(countdownTimer)
        holdEnd()
    })
</script>

<svelte:window on:keydown|capture={onRecordKeyDown} on:keyup|capture={onRecordKeyUp} on:click={closeMenus} />

<div class="editor">
    <!-- PHRASES -->
    <section class="phrases">
        <div class="section-head">
            <h3>{tr("Фразы", "Phrases")}</h3>
            <div class="lang-tabs">
                {#each LANGS as l}
                    <button class:active={phraseLang === l} on:click={() => (phraseLang = l)}>
                        {l.toUpperCase()} <small>{(draft.phrases[l] || []).length}</small>
                    </button>
                {/each}
            </div>
        </div>

        <ol class="phrase-list">
            {#each phrases as p, i}
                <li>
                    <input value={p} on:input={e => updatePhrase(i, e.currentTarget.value)} />
                    <button class="icon" title={tr("Удалить", "Remove")} on:click={() => removePhrase(i)}>✕</button>
                </li>
            {/each}
            <li class="new">
                <input
                    bind:value={newPhrase}
                    placeholder={tr("Новая фраза, например: открой {название}", "New phrase, e.g. open {name}")}
                    on:keydown={e => e.key === "Enter" && addPhrase()}
                />
                <button class="icon add" title={tr("Добавить", "Add")} on:click={addPhrase}>＋</button>
            </li>
        </ol>
        <p class="hint">
            {tr(
                "Часть фразы в {фигурных скобках} станет переменной: «открой {название}» поймёт «открой блокнот», а {название} можно вставить в шаги.",
                "A part in {braces} becomes a variable: “open {name}” matches “open notepad”, and {name} can be used in steps."
            )}
        </p>
        <p class="hint">
            {tr(
                "Синонимы подставляются сами: «открой ютуб» поймёт и «включи», «запусти», «вруби ютуб». Варианты: «(открой|покажи) ютуб», необязательные слова: «открой [мне] ютуб». Фраза с «=» в начале берётся как есть, без синонимов. Свои синонимы: файл synonyms.toml в папке команд.",
                "Synonyms are added automatically: “open youtube” also matches “launch”, “start”, “run youtube”. Alternatives: “(open|show) youtube”, optional words: “open [the] site”. A phrase starting with “=” is used as written, without synonyms. Your own synonyms: synonyms.toml in the commands folder."
            )}
        </p>
    </section>

    <!-- STEPS -->
    <section class="steps">
        <div class="section-head toolbar">
            <h3>{tr("Действия", "Actions")}</h3>
            {#if isSteps}
                <div class="groups">
                    {#each GROUPS as g, gi}
                        <div class="group">
                            <button
                                class="group-btn"
                                class:active={openMenu === g.id}
                                title={`${g.label[lang]}  Ctrl+${gi + 1}`}
                                on:click|stopPropagation={() => (openMenu = openMenu === g.id ? null : g.id)}
                            >{g.icon}<span>+</span></button>
                            {#if openMenu === g.id}
                                <ul class="step-menu">
                                    <li class="menu-title">{g.label[lang]} <kbd>Ctrl+{gi + 1}</kbd></li>
                                    {#each stepsOf(g.id) as def, di}
                                        <li class:soon={def.soon}>
                                            <button class="menu-item" on:click|stopPropagation={() => addStep(def)}>
                                                <span class="step-icon">{def.icon}</span>
                                                <span class="menu-label">{def.label[lang]}</span>
                                                {#if di < 10}<kbd>Ctrl+{(di + 1) % 10}</kbd>{/if}
                                            </button>
                                            <button class="q" title={tr("Справка", "Help")} on:click|stopPropagation={() => (help = def)}>?</button>
                                        </li>
                                    {/each}
                                </ul>
                            {/if}
                        </div>
                    {/each}
                </div>
            {/if}
            <div class="main-buttons">
                <button
                    class="icon big code-btn"
                    class:active={codeMode}
                    title={codeMode ? tr("Вернуться к действиям", "Back to actions") : tr("Код команды", "Command code")}
                    on:click={() => (codeMode ? closeCode() : openCode())}
                >{"</>"}</button>
                <button class="icon big" title={tr("Выполнить через 2 секунды", "Run in 2 seconds")} on:click={runSoon}>
                    {runCountdown > 0 ? runCountdown : "▷|"}
                </button>
                <button class="icon big" title={saveHint} disabled={!canSave} on:click={save}>💾</button>
                <button
                    class="icon big hold"
                    title={tr("Выйти без сохранения (удерживайте)", "Exit without saving (hold)")}
                    on:mousedown={holdStart}
                    on:mouseup={holdEnd}
                    on:mouseleave={holdEnd}
                >
                    ✕
                    <span class="hold-bar" style="width: {holdProgress}%"></span>
                </button>
            </div>
        </div>

        {#if problem}
            <p class="problem">⚠ {problem}</p>
        {/if}

        {#if codeMode || !isSteps}
            <div class="code">
                {#if !isSteps && convertible}
                    <div class="convert">
                        <span>
                            {tr(
                                `Команда типа «${draft.type}» написана вручную. Её можно перевести в шаги конструктора: действие останется тем же.`,
                                `This “${draft.type}” command was written by hand. It can be turned into builder steps with the same effect.`
                            )}
                        </span>
                        <button on:click={convertToSteps}>{tr("Перевести в шаги", "Convert to steps")}</button>
                    </div>
                {:else if !isSteps}
                    <p class="legacy">
                        {tr(
                            `Команда типа «${draft.type}»: её код редактируется здесь как текст.`,
                            `A “${draft.type}” command: edit its code here as text.`
                        )}
                    </p>
                {/if}

                {#if !codeMode}
                    <button on:click={openCode}>{tr("Открыть код", "Open code")}</button>
                {:else}
                    <div class="code-tabs">
                        {#if scriptFile}
                            <button class:active={codeTab === "script"} on:click={() => (codeTab = "script")}>{scriptFile}</button>
                        {/if}
                        <button class:active={codeTab === "toml"} on:click={() => (codeTab = "toml")}>command.toml</button>
                        <span class="code-status">{scriptStatus}</span>
                    </div>
                    {#if codeTab === "script" && scriptFile}
                        <textarea class="code-area" spellcheck="false" bind:value={scriptText}></textarea>
                        <div class="code-actions">
                            <button disabled={scriptText === scriptLoaded} on:click={saveScript}>{tr("Сохранить скрипт", "Save script")}</button>
                            {#if draft.type === "ahk"}
                                <small>{tr("Изменённый скрипт запускается встроенным AutoHotkey вместо старого .exe.", "An edited script runs with the bundled AutoHotkey instead of the old .exe.")}</small>
                            {/if}
                        </div>
                    {:else}
                        <textarea class="code-area" spellcheck="false" bind:value={tomlText} on:input={() => (tomlDirty = true)}></textarea>
                        <div class="code-actions">
                            <button disabled={!tomlDirty} on:click={applyToml}>{tr("Применить", "Apply")}</button>
                            <small>{tr("Описание команды в формате TOML: фразы, тип, шаги.", "The command in TOML: phrases, type, steps.")}</small>
                        </div>
                    {/if}
                    {#if codeError}<p class="problem">⚠ {codeError}</p>{/if}
                {/if}
            </div>
        {:else if steps.length === 0}
            <p class="empty">{tr("Добавьте первое действие кнопками выше.", "Add the first action with the buttons above.")}</p>
        {:else}
            <ol class="step-list">
                {#each steps as step, i (i)}
                    {@const def = STEP_BY_DO[step.do]}
                    <li
                        class="step"
                        class:selected={selectedStep === i}
                        class:block-edge={step.do === "end" || step.do === "else" || def?.block}
                        class:soon={def?.soon}
                        style="--level: {levels[i]}"
                        draggable="true"
                        class:drop-target={dragOver === i && dragFrom !== i}
                        on:dragstart={e => onDragStart(e, i)}
                        on:dragover|preventDefault={() => (dragOver = i)}
                        on:dragleave={() => { if (dragOver === i) dragOver = -1 }}
                        on:dragend={() => { dragFrom = -1; dragOver = -1 }}
                        on:drop|preventDefault={() => onDrop(i)}
                        on:click={() => (selectedStep = i)}
                    >
                        <span class="grip" title={tr("Перетащите", "Drag")}>⋮⋮</span>
                        <span class="step-icon">{def?.icon ?? "?"}</span>
                        <span class="step-label">{def?.label[lang] ?? step.do}</span>

                        {#if def}
                            {#each def.fields as fl}
                                <label class="field field-{fl.type}">
                                    {#if fl.type !== "bool"}<span>{fl.label[lang]}:</span>{/if}
                                    {#if fl.type === "text"}
                                        <input
                                            value={step[fl.key] ?? ""}
                                            placeholder={fl.placeholder ?? ""}
                                            on:input={e => setField(i, fl.key, e.currentTarget.value)}
                                        />
                                        {#if selectedStep === i && placeholders.length}
                                            {#each placeholders as ph}
                                                <button class="chip" on:click|stopPropagation={() => insertPlaceholder(i, fl.key, ph)}>{`{${ph}}`}</button>
                                            {/each}
                                        {/if}
                                    {:else if fl.type === "hotkey"}
                                        <input
                                            class:recording={recording?.step === i && recording?.key === fl.key}
                                            value={recording?.step === i && recording?.key === fl.key ? tr("нажмите клавиши…", "press the keys…") : step[fl.key] ?? ""}
                                            placeholder={fl.placeholder ?? ""}
                                            readonly={recording?.step === i}
                                            on:input={e => setField(i, fl.key, e.currentTarget.value)}
                                        />
                                        <button
                                            class="chip"
                                            title={tr("Записать сочетание: нажмите и затем нужные клавиши. Сочетания с Win и Alt+Tab Windows перехватывает, их впишите вручную.", "Record a shortcut: click, then press the keys. Windows intercepts Win and Alt+Tab shortcuts, type those by hand.")}
                                            on:click|stopPropagation|preventDefault={() => startRecording(i, fl.key)}
                                        >{recording?.step === i && recording?.key === fl.key ? "■" : "⏺"}</button>
                                    {:else if fl.type === "textarea"}
                                        <textarea
                                            rows="3"
                                            value={step[fl.key] ?? ""}
                                            placeholder={fl.placeholder ?? ""}
                                            on:input={e => setField(i, fl.key, e.currentTarget.value)}
                                        ></textarea>
                                    {:else if fl.type === "number"}
                                        <input
                                            type="number"
                                            value={step[fl.key] ?? 0}
                                            on:input={e => setField(i, fl.key, Number(e.currentTarget.value))}
                                        />
                                    {:else if fl.type === "bool"}
                                        <input
                                            type="checkbox"
                                            checked={!!step[fl.key]}
                                            on:change={e => setField(i, fl.key, e.currentTarget.checked)}
                                        />
                                        <span>{fl.label[lang]}</span>
                                    {:else if fl.type === "select"}
                                        <select value={step[fl.key]} on:change={e => setField(i, fl.key, e.currentTarget.value)}>
                                            {#each fl.options ?? [] as o}
                                                <option value={o.value}>{o.label[lang]}</option>
                                            {/each}
                                        </select>
                                    {:else if fl.type === "optbool"}
                                        <select
                                            value={step[fl.key] === undefined || step[fl.key] === null ? "" : String(step[fl.key])}
                                            on:change={e => {
                                                const v = e.currentTarget.value
                                                setField(i, fl.key, v === "" ? null : v === "true")
                                            }}
                                        >
                                            <option value="">{tr("переключить", "toggle")}</option>
                                            <option value="true">{tr("включить", "enable")}</option>
                                            <option value="false">{tr("выключить", "disable")}</option>
                                        </select>
                                    {:else if fl.type === "list"}
                                        <input
                                            value={(step[fl.key] ?? []).join("/")}
                                            placeholder={fl.placeholder ?? ""}
                                            on:input={e => setField(i, fl.key, e.currentTarget.value.split("/").map(v => v.trim()))}
                                        />
                                    {/if}
                                </label>
                            {/each}
                        {/if}

                        <span class="row-buttons">
                            <button class="icon" title="?" on:click|stopPropagation={() => (help = def ?? null)}>?</button>
                            <button class="icon" title={tr("Выше", "Up")} on:click|stopPropagation={() => moveStep(i, -1)}>↑</button>
                            <button class="icon" title={tr("Ниже", "Down")} on:click|stopPropagation={() => moveStep(i, 1)}>↓</button>
                            <button class="icon" title={tr("Удалить", "Remove")} on:click|stopPropagation={() => removeStep(i)}>✕</button>
                        </span>
                    </li>
                {/each}
            </ol>
        {/if}
    </section>

    {#if help}
        <aside class="help">
            <div class="help-head">
                <span class="step-icon">{help.icon}</span>
                <h4>{help.label[lang]}</h4>
                {#if help.soon}<span class="badge">{tr("скоро", "soon")}</span>{/if}
                <button class="icon" on:click={() => (help = null)}>✕</button>
            </div>
            <p>{help.help[lang]}</p>
        </aside>
    {/if}

    <footer class="editor-footer">
        <span>{tr("Набор", "Pack")}: <b>{packName}</b></span>
        <span class="id">id: {draft.id}</span>
    </footer>
</div>

<style lang="scss">
    $accent: #52fefe;
    $line: rgba(255, 255, 255, 0.08);

    .editor {
        display: grid;
        grid-template-columns: minmax(240px, 32%) 1fr;
        grid-template-rows: 1fr auto auto;
        gap: 12px 16px;
        height: 100%;
        min-height: 0;
    }

    section {
        min-height: 0;
        overflow: auto;
        background: rgba(255, 255, 255, 0.02);
        border: 1px solid $line;
        border-radius: 6px;
        padding: 10px 12px;
    }

    .section-head {
        display: flex;
        align-items: center;
        gap: 10px;
        margin-bottom: 8px;
        h3 { margin: 0; font-size: 0.95rem; font-weight: 600; }
    }

    .toolbar { flex-wrap: wrap; position: sticky; top: -10px; background: #1a1b1e; z-index: 3; padding: 4px 0; }

    .lang-tabs {
        margin-left: auto;
        display: flex;
        gap: 4px;
        button {
            background: transparent;
            border: 1px solid $line;
            color: #aaa;
            border-radius: 4px;
            padding: 2px 8px;
            cursor: pointer;
            &.active { color: $accent; border-color: rgba(82, 254, 254, 0.5); }
            small { opacity: 0.6; }
        }
    }

    .phrase-list {
        list-style: decimal;
        padding-left: 22px;
        margin: 0;
        li { margin: 4px 0; display: flex; gap: 4px; align-items: center; }
        li.new { list-style: none; margin-left: -22px; padding-left: 22px; }
        input { flex: 1; }
    }

    input, textarea, select {
        background: rgba(0, 0, 0, 0.3);
        border: 1px solid $line;
        border-bottom-color: rgba(255, 255, 255, 0.2);
        color: #eee;
        border-radius: 3px;
        padding: 3px 6px;
        font-size: 0.85rem;
        min-width: 0;
        &:focus { outline: none; border-color: rgba(82, 254, 254, 0.5); }
    }
    textarea { font-family: monospace; width: 100%; resize: vertical; }

    .hint { font-size: 0.75rem; color: #888; margin-top: 10px; }

    button.icon {
        background: transparent;
        border: none;
        color: #888;
        cursor: pointer;
        padding: 2px 6px;
        border-radius: 3px;
        &:hover:not(:disabled) { color: #fff; background: rgba(255, 255, 255, 0.06); }
        &:disabled { opacity: 0.3; cursor: not-allowed; }
        &.add { color: $accent; font-size: 1.1rem; }
        &.big { font-size: 1.1rem; min-width: 34px; }
    }

    .groups { display: flex; gap: 4px; }
    .group { position: relative; }
    .group-btn {
        background: transparent;
        border: 1px solid transparent;
        color: #ccc;
        border-radius: 4px;
        padding: 3px 8px;
        cursor: pointer;
        font-size: 1rem;
        span { font-size: 0.7rem; color: $accent; margin-left: 1px; }
        &:hover, &.active { border-color: rgba(82, 254, 254, 0.4); background: rgba(82, 254, 254, 0.06); }
    }

    .step-menu {
        position: absolute;
        top: 110%;
        left: 0;
        z-index: 10;
        list-style: none;
        margin: 0;
        padding: 4px;
        min-width: 330px;
        background: #25262b;
        border: 1px solid rgba(255, 255, 255, 0.15);
        border-radius: 6px;
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5);
        li { display: flex; align-items: center; }
        li.soon .menu-label::after { content: " ⏳"; font-size: 0.75em; }
        .menu-title { font-size: 0.75rem; color: #888; padding: 4px 8px; justify-content: space-between; }
    }
    .menu-item {
        flex: 1;
        display: flex;
        align-items: center;
        gap: 8px;
        background: transparent;
        border: none;
        color: #ddd;
        text-align: left;
        padding: 6px 8px;
        border-radius: 4px;
        cursor: pointer;
        &:hover { background: rgba(82, 254, 254, 0.08); }
        .menu-label { flex: 1; }
    }
    kbd { font-size: 0.7rem; color: #777; font-family: inherit; }
    .q {
        background: transparent;
        border: none;
        color: #999;
        font-weight: 700;
        cursor: pointer;
        padding: 4px 8px;
        &:hover { color: $accent; }
    }

    .main-buttons { margin-left: auto; display: flex; gap: 2px; }
    .hold { position: relative; overflow: hidden; }
    .hold-bar { position: absolute; left: 0; bottom: 0; height: 2px; background: #f87171; transition: width 0.08s linear; }

    .problem { color: #fbbf24; font-size: 0.8rem; margin: 0 0 8px; }
    .legacy, .empty { color: #999; font-size: 0.85rem; }

    .code { display: flex; flex-direction: column; gap: 8px; height: calc(100% - 50px); min-height: 260px; }
    .convert {
        display: flex; align-items: center; gap: 10px; font-size: 0.85rem;
        padding: 8px 10px; border: 1px solid rgba(82, 254, 254, 0.3); border-radius: 4px;
        span { flex: 1; opacity: 0.85; }
    }
    .code-tabs {
        display: flex; gap: 4px; align-items: center;
        button { font-family: Consolas, monospace; font-size: 0.8rem; }
        button.active { border-color: $accent; }
        .code-status { margin-left: auto; font-size: 0.8rem; color: $accent; }
    }
    .code-area {
        flex: 1; min-height: 200px; resize: none;
        background: rgba(0, 0, 0, 0.35); color: #e6edf3;
        border: 1px solid $line; border-radius: 4px; padding: 8px 10px;
        font: 0.82rem/1.45 Consolas, "Cascadia Mono", monospace; tab-size: 4; white-space: pre;
        &:focus { outline: none; border-color: $accent; }
    }
    .code-actions { display: flex; align-items: center; gap: 10px; small { opacity: 0.6; } }
    .code-btn { font-family: Consolas, monospace; font-size: 0.85rem; }
    .code-btn.active { color: $accent; }

    .step-list { list-style: none; margin: 0; padding: 0; }
    .step {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px 10px;
        padding: 5px 6px 5px calc(6px + var(--level) * 22px);
        border-left: 2px solid transparent;
        border-radius: 3px;
        cursor: default;
        &:hover { background: rgba(255, 255, 255, 0.03); }
        &.selected { background: rgba(82, 254, 254, 0.05); border-left-color: $accent; }
        &.block-edge .step-label { color: #b4a7ff; }
        &.soon .step-label::after { content: " ⏳"; font-size: 0.75em; }
    }
    .grip { color: #555; cursor: grab; font-size: 0.7rem; letter-spacing: -2px; }
    .step-icon { width: 22px; text-align: center; color: #b4a7ff; font-weight: 700; }
    .step-label { color: #ddd; font-size: 0.88rem; }
    .field {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        font-size: 0.8rem;
        color: #999;
        input:not([type="checkbox"]) { width: 150px; }
        &.field-number input { width: 80px; }
        &.field-textarea { flex-basis: 100%; flex-direction: column; align-items: stretch; }
        &.field-list input { width: 240px; }
    }
    .chip {
        background: rgba(180, 167, 255, 0.12);
        border: none;
        color: #b4a7ff;
        border-radius: 10px;
        font-size: 0.7rem;
        padding: 1px 6px;
        cursor: pointer;
    }
    .row-buttons { margin-left: auto; display: flex; opacity: 0.5; }
    .step:hover .row-buttons, .step.selected .row-buttons { opacity: 1; }

    .help {
        grid-column: 1 / -1;
        border: 1px solid rgba(180, 167, 255, 0.5);
        border-radius: 6px;
        padding: 8px 12px;
        background: rgba(180, 167, 255, 0.05);
        .help-head { display: flex; align-items: center; gap: 8px; h4 { margin: 0; flex: 1; } }
        p { margin: 6px 0 0; font-size: 0.85rem; color: #ccc; }
        .badge { font-size: 0.7rem; color: #fbbf24; border: 1px solid #fbbf24; border-radius: 8px; padding: 0 6px; }
    }

    .editor-footer {
        grid-column: 1 / -1;
        display: flex;
        justify-content: space-between;
        font-size: 0.75rem;
        color: #777;
        .id { font-family: monospace; }
    }
    .step.drop-target {
        box-shadow: inset 0 2px 0 0 var(--accent, #00e5ff);
    }
    input.recording {
        outline: 2px solid #e74c3c;
        color: #e74c3c;
    }
</style>
