// Catalog of command builder steps: menus, labels, fields and help texts.
// Step objects match the Rust `Step` enum (crates/jarvis-core/src/commands/steps.rs).

export type Lang = "ru" | "en"
export type L10n = { ru: string; en: string }

export type FieldType = "text" | "textarea" | "number" | "bool" | "select" | "list" | "optbool"

export interface StepField {
    key: string
    type: FieldType
    label: L10n
    placeholder?: string
    options?: { value: string; label: L10n }[]
}

export interface StepDef {
    do: string
    group: GroupId
    icon: string
    label: L10n
    help: L10n
    fields: StepField[]
    defaults: Record<string, any>
    /** opens a block that needs `end` */
    block?: boolean
    /** not available yet in the runner */
    soon?: boolean
}

export type GroupId = "conditions" | "actions" | "utilities" | "input" | "web"

export interface Group {
    id: GroupId
    icon: string
    label: L10n
}

export const GROUPS: Group[] = [
    { id: "conditions", icon: "❓", label: { ru: "Добавить условие", en: "Add condition" } },
    { id: "actions", icon: "⚡", label: { ru: "Добавить действие", en: "Add action" } },
    { id: "utilities", icon: "🔧", label: { ru: "Добавить полезное действие", en: "Add utility" } },
    { id: "input", icon: "🖱️", label: { ru: "Добавить действие ввода", en: "Add input action" } },
    { id: "web", icon: "🌐", label: { ru: "Добавить веб-действие", en: "Add web action" } },
]

const OPS = [
    { value: "eq", label: { ru: "равно", en: "equals" } },
    { value: "ne", label: { ru: "не равно", en: "not equal" } },
    { value: "contains", label: { ru: "содержит", en: "contains" } },
    { value: "gt", label: { ru: "больше", en: "greater than" } },
    { value: "lt", label: { ru: "меньше", en: "less than" } },
    { value: "empty", label: { ru: "пусто", en: "is empty" } },
    { value: "not_empty", label: { ru: "не пусто", en: "is not empty" } },
]

const f = {
    apps: { key: "apps", type: "list" as FieldType, label: { ru: "Программы", en: "Programs" }, placeholder: "chrome.exe/firefox.exe" },
    process: { key: "process", type: "text" as FieldType, label: { ru: "Процесс", en: "Process" }, placeholder: "notepad.exe" },
    varName: { key: "name", type: "text" as FieldType, label: { ru: "Переменная", en: "Variable" }, placeholder: "имя" },
    op: { key: "op", type: "select" as FieldType, label: { ru: "Условие", en: "Condition" }, options: OPS },
    value: { key: "value", type: "text" as FieldType, label: { ru: "Значение", en: "Value" } },
    selector: { key: "selector", type: "text" as FieldType, label: { ru: "Элемент (CSS)", en: "Element (CSS)" }, placeholder: "button.play" },
    saveTo: { key: "save_to", type: "text" as FieldType, label: { ru: "Сохранить в", en: "Save to" } },
    phrase: { key: "phrase", type: "text" as FieldType, label: { ru: "Фраза", en: "Phrase" } },
    url: { key: "url", type: "text" as FieldType, label: { ru: "Ссылка", en: "URL" }, placeholder: "https://" },
}

const PLACEHOLDER_HINT = {
    ru: " В тексте можно использовать {переменные} и части фразы, например {название}.",
    en: " Text can use {variables} and parts of the phrase, e.g. {name}.",
}

function hint(l: L10n): L10n {
    return { ru: l.ru + PLACEHOLDER_HINT.ru, en: l.en + PLACEHOLDER_HINT.en }
}

export const STEPS: StepDef[] = [
    // ### CONDITIONS
    {
        do: "if_app_active", group: "conditions", icon: "{", block: true,
        label: { ru: "Если активна программа", en: "If program is active" },
        help: { ru: "Шаги внутри блока выполнятся, только если окно одной из программ сейчас на переднем плане. Несколько программ разделяйте «/».", en: "Steps inside run only if a window of one of these programs is in the foreground. Separate programs with “/”." },
        fields: [f.apps], defaults: { apps: [] },
    },
    {
        do: "if_app_running", group: "conditions", icon: "{", block: true,
        label: { ru: "Если запущена программа", en: "If program is running" },
        help: { ru: "Шаги внутри блока выполнятся, если запущена хотя бы одна из программ (даже свёрнутая).", en: "Steps inside run if at least one of the programs is running (even minimized)." },
        fields: [f.apps], defaults: { apps: [] },
    },
    {
        do: "if_site_open", group: "conditions", icon: "{", block: true, soon: true,
        label: { ru: "Если открыт вебсайт", en: "If website is open" },
        help: { ru: "Проверяет адрес активной вкладки браузера. Нужно расширение браузера Jarvis (появится в следующей версии).", en: "Checks the URL of the active browser tab. Needs the Jarvis browser extension (next version)." },
        fields: [{ key: "sites", type: "list", label: { ru: "Сайты", en: "Sites" }, placeholder: "youtube.com/vk.com" }], defaults: { sites: [] },
    },
    {
        do: "if_site_selection", group: "conditions", icon: "{", block: true, soon: true,
        label: { ru: "Если на сайте выделено", en: "If text is selected on site" },
        help: { ru: "Выполняет блок, если на странице выделен текст. Нужно расширение браузера Jarvis (появится в следующей версии).", en: "Runs the block if text is selected on the page. Needs the Jarvis browser extension (next version)." },
        fields: [], defaults: {},
    },
    {
        do: "if_var", group: "conditions", icon: "{", block: true,
        label: { ru: "Если значение переменной", en: "If variable value" },
        help: { ru: "Сравнивает переменную со значением. Сравнение без учёта регистра, «больше/меньше» работают с числами.", en: "Compares a variable with a value. Case-insensitive; greater/less compare numbers." },
        fields: [f.varName, f.op, f.value], defaults: { name: "", op: "eq", value: "" },
    },
    {
        do: "random", group: "conditions", icon: "🎲", block: true,
        label: { ru: "Блок случайного действия", en: "Random action block" },
        help: { ru: "Выполняет одно случайно выбранное действие (или вложенный блок) из тех, что внутри.", en: "Runs one randomly chosen step (or nested block) from inside." },
        fields: [], defaults: {},
    },
    {
        do: "repeat", group: "conditions", icon: "🔁", block: true,
        label: { ru: "Цикл", en: "Loop" },
        help: { ru: "Повторяет шаги внутри блока заданное число раз (не больше 1000).", en: "Repeats the steps inside the given number of times (up to 1000)." },
        fields: [{ key: "times", type: "number", label: { ru: "Раз", en: "Times" } }], defaults: { times: 2 },
    },
    {
        do: "else", group: "conditions", icon: "}{",
        label: { ru: "Иначе", en: "Else" },
        help: { ru: "Делит блок условия: шаги после «Иначе» выполнятся, если условие не выполнено.", en: "Splits a condition block: steps after Else run when the condition is false." },
        fields: [], defaults: {},
    },
    {
        do: "end", group: "conditions", icon: "}",
        label: { ru: "Конец", en: "End" },
        help: { ru: "Закрывает блок условия, цикла или случайного действия.", en: "Closes a condition, loop or random block." },
        fields: [], defaults: {},
    },
    {
        do: "break", group: "conditions", icon: "✋",
        label: { ru: "Прервать", en: "Break" },
        help: { ru: "Внутри цикла выходит из него. Вне цикла останавливает команду.", en: "Inside a loop exits it. Outside a loop stops the command." },
        fields: [], defaults: {},
    },
    {
        do: "while_var", group: "conditions", icon: "🔁", block: true,
        label: { ru: "Цикл пока", en: "While loop" },
        help: { ru: "Повторяет шаги, пока условие для переменной выполняется (не больше 10 000 раз).", en: "Repeats the steps while the variable condition holds (up to 10,000 times)." },
        fields: [f.varName, f.op, f.value], defaults: { name: "", op: "eq", value: "" },
    },

    // ### ACTIONS
    {
        do: "open", group: "actions", icon: "📂",
        label: { ru: "Открыть файл или программу", en: "Open file or program" },
        help: hint({ ru: "Запускает программу, открывает файл, папку или ссылку. Можно указать имя программы (notepad), полный путь или адрес сайта.", en: "Starts a program, opens a file, folder or link. Use a program name (notepad), a full path or a website address." }),
        fields: [
            { key: "target", type: "text", label: { ru: "Что открыть", en: "Target" }, placeholder: "notepad" },
            { key: "args", type: "list", label: { ru: "Аргументы", en: "Arguments" } },
        ],
        defaults: { target: "", args: [] },
    },
    {
        do: "close", group: "actions", icon: "✖",
        label: { ru: "Закрыть программу", en: "Close program" },
        help: { ru: "Закрывает все процессы с этим именем.", en: "Closes all processes with this name." },
        fields: [f.process], defaults: { process: "" },
    },
    {
        do: "show_window", group: "actions", icon: "🗔",
        label: { ru: "Показать окно", en: "Show window" },
        help: { ru: "Разворачивает окно программы и выводит его на передний план.", en: "Restores the program's window and brings it to the front." },
        fields: [f.process], defaults: { process: "" },
    },
    {
        do: "http", group: "actions", icon: "🌐",
        label: { ru: "Веб-запрос", en: "Web request" },
        help: hint({ ru: "Отправляет HTTP-запрос. Ответ можно сохранить в переменную.", en: "Sends an HTTP request. The response can be saved to a variable." }),
        fields: [
            { key: "method", type: "select", label: { ru: "Метод", en: "Method" }, options: ["get", "post", "put", "delete"].map(m => ({ value: m, label: { ru: m.toUpperCase(), en: m.toUpperCase() } })) },
            f.url,
            { key: "body", type: "textarea", label: { ru: "Тело", en: "Body" } },
            f.saveTo,
        ],
        defaults: { method: "get", url: "", body: "", save_to: "" },
    },
    {
        do: "bat", group: "actions", icon: "📜",
        label: { ru: ".bat скрипт", en: ".bat script" },
        help: hint({ ru: "Выполняет команды Windows (cmd). «Ждать» — следующий шаг начнётся после завершения скрипта.", en: "Runs Windows (cmd) commands. “Wait” makes the next step start after the script finishes." }),
        fields: [
            { key: "script", type: "textarea", label: { ru: "Скрипт", en: "Script" }, placeholder: "echo Hello" },
            { key: "wait", type: "bool", label: { ru: "Ждать", en: "Wait" } },
        ],
        defaults: { script: "", wait: false },
    },
    {
        do: "say", group: "actions", icon: "🗣",
        label: { ru: "Сказать", en: "Say" },
        help: hint({ ru: "Произносит текст голосом Windows (работает без интернета).", en: "Speaks the text with the Windows voice (works offline)." }),
        fields: [{ key: "text", type: "text", label: { ru: "Текст", en: "Text" } }], defaults: { text: "" },
    },
    {
        do: "play", group: "actions", icon: "▶",
        label: { ru: "Произнести звук/аудио", en: "Play sound/audio" },
        help: { ru: "Проигрывает звук из голосового пакета (например ok1) или аудиофайл по пути.", en: "Plays a voice pack sound (e.g. ok1) or an audio file by path." },
        fields: [{ key: "sound", type: "text", label: { ru: "Звук или файл", en: "Sound or file" }, placeholder: "ok1" }], defaults: { sound: "" },
    },
    {
        do: "run_phrase", group: "actions", icon: "⬆",
        label: { ru: "Выполнить голосовую команду", en: "Run voice command" },
        help: hint({ ru: "Выполняет фразу так, как будто её сказали вслух (после текущей команды).", en: "Runs a phrase as if it was spoken (after the current command)." }),
        fields: [f.phrase], defaults: { phrase: "" },
    },

    // ### UTILITIES
    {
        do: "wait", group: "utilities", icon: "⏸",
        label: { ru: "Подождать", en: "Wait" },
        help: { ru: "Пауза перед следующим шагом, в миллисекундах (1000 = 1 секунда).", en: "Pause before the next step, in milliseconds (1000 = 1 second)." },
        fields: [{ key: "ms", type: "number", label: { ru: "мс", en: "ms" } }], defaults: { ms: 1000 },
    },
    {
        do: "wait_phrase", group: "utilities", icon: "⏭", soon: true,
        label: { ru: "Подождать следующую фразу", en: "Wait for next phrase" },
        help: { ru: "Ждёт, пока вы скажете следующую фразу, и сохраняет её в переменную (появится в следующей версии).", en: "Waits for your next phrase and saves it to a variable (next version)." },
        fields: [f.saveTo, { key: "timeout_ms", type: "number", label: { ru: "Ждать, мс", en: "Timeout, ms" } }],
        defaults: { save_to: "фраза", timeout_ms: 10000 },
    },
    {
        do: "schedule", group: "utilities", icon: "📅",
        label: { ru: "Запланировать событие", en: "Schedule event" },
        help: hint({ ru: "Выполнит фразу через заданное время, не задерживая команду.", en: "Runs a phrase after the delay without holding up the command." }),
        fields: [f.phrase, { key: "delay_ms", type: "number", label: { ru: "Через, мс", en: "After, ms" } }],
        defaults: { phrase: "", delay_ms: 60000 },
    },
    {
        do: "set_var", group: "utilities", icon: "{}",
        label: { ru: "Задать значение переменной", en: "Set variable" },
        help: hint({ ru: "Сохраняет значение. Переменные общие для всех команд, пока работает ассистент.", en: "Stores a value. Variables are shared by all commands while the assistant runs." }),
        fields: [f.varName, f.value], defaults: { name: "", value: "" },
    },
    {
        do: "toggle_pack", group: "utilities", icon: "🔀",
        label: { ru: "Вкл/Выкл коллекцию", en: "Enable/disable pack" },
        help: { ru: "Включает или выключает набор команд. Если ничего не выбрано, переключает.", en: "Enables or disables a command pack. Toggles when nothing is chosen." },
        fields: [
            { key: "pack", type: "text", label: { ru: "Набор", en: "Pack" } },
            { key: "enabled", type: "optbool", label: { ru: "Состояние", en: "State" } },
        ],
        defaults: { pack: "" },
    },
    {
        do: "notify", group: "utilities", icon: "🔔",
        label: { ru: "Уведомить", en: "Notify" },
        help: hint({ ru: "Показывает уведомление Windows.", en: "Shows a Windows notification." }),
        fields: [
            { key: "title", type: "text", label: { ru: "Заголовок", en: "Title" }, placeholder: "Jarvis" },
            { key: "text", type: "text", label: { ru: "Текст", en: "Text" } },
        ],
        defaults: { title: "", text: "" },
    },
    {
        do: "comment", group: "utilities", icon: "💬",
        label: { ru: "Комментарий", en: "Comment" },
        help: { ru: "Заметка для себя, ничего не выполняет.", en: "A note for yourself, does nothing." },
        fields: [{ key: "text", type: "text", label: { ru: "Текст", en: "Text" } }], defaults: { text: "" },
    },

    // ### INPUT
    {
        do: "keys", group: "input", icon: "⌨",
        label: { ru: "Нажать сочетание клавиш", en: "Press key combination" },
        help: { ru: "Клавиши через «+»: ctrl+shift+esc, win+d, alt+f4, f5, enter, playpause.", en: "Keys joined with “+”: ctrl+shift+esc, win+d, alt+f4, f5, enter, playpause." },
        fields: [{ key: "combo", type: "text", label: { ru: "Клавиши", en: "Keys" }, placeholder: "ctrl+c" }], defaults: { combo: "" },
    },
    {
        do: "aim_cursor", group: "input", icon: "🎯", soon: true,
        label: { ru: "Прицелить курсор", en: "Aim cursor" },
        help: { ru: "Запускает интерактив: экран делится на квадраты, вы называете цифры, и курсор встаёт в нужную точку. Можно сказать «назад», «открыть» или «отмена» (появится в следующей версии).", en: "Starts an interactive grid: say digits to place the cursor. Say “back”, “open” or “cancel” (next version)." },
        fields: [], defaults: {},
    },
    {
        do: "move_cursor", group: "input", icon: "↖",
        label: { ru: "Переместить курсор", en: "Move cursor" },
        help: { ru: "Ставит курсор в точку экрана (в пикселях) или сдвигает его, если включено «Относительно».", en: "Moves the cursor to a screen point (pixels), or by an offset when “Relative” is on." },
        fields: [
            { key: "x", type: "number", label: { ru: "X", en: "X" } },
            { key: "y", type: "number", label: { ru: "Y", en: "Y" } },
            { key: "relative", type: "bool", label: { ru: "Относительно", en: "Relative" } },
        ],
        defaults: { x: 0, y: 0, relative: false },
    },
    {
        do: "hover_element", group: "input", icon: "🔍", soon: true,
        label: { ru: "Навести курсор на элемент", en: "Hover over element" },
        help: { ru: "Находит кнопку или пункт меню в активном окне по названию и наводит на него курсор (появится в следующей версии).", en: "Finds a button or menu item in the active window by name and moves the cursor to it (next version)." },
        fields: [{ key: "name", type: "text", label: { ru: "Название", en: "Name" }, placeholder: "{название}" }], defaults: { name: "" },
    },
    {
        do: "mouse", group: "input", icon: "🖱",
        label: { ru: "Нажать кнопку мыши", en: "Mouse button" },
        help: { ru: "Нажимает кнопку мыши там, где сейчас курсор.", en: "Presses a mouse button where the cursor is." },
        fields: [
            { key: "button", type: "select", label: { ru: "Кнопка", en: "Button" }, options: [
                { value: "left", label: { ru: "Левая", en: "Left" } },
                { value: "right", label: { ru: "Правая", en: "Right" } },
                { value: "middle", label: { ru: "Средняя", en: "Middle" } },
            ] },
            { key: "kind", type: "select", label: { ru: "Как", en: "How" }, options: [
                { value: "click", label: { ru: "Клик", en: "Click" } },
                { value: "double", label: { ru: "Двойной клик", en: "Double click" } },
                { value: "down", label: { ru: "Зажать", en: "Press" } },
                { value: "up", label: { ru: "Отпустить", en: "Release" } },
            ] },
        ],
        defaults: { button: "left", kind: "click" },
    },
    {
        do: "scroll", group: "input", icon: "↕",
        label: { ru: "Прокрутить колесо мыши", en: "Scroll mouse wheel" },
        help: { ru: "Положительное число — вниз, отрицательное — вверх.", en: "Positive scrolls down, negative scrolls up." },
        fields: [
            { key: "amount", type: "number", label: { ru: "Шагов", en: "Steps" } },
            { key: "horizontal", type: "bool", label: { ru: "По горизонтали", en: "Horizontal" } },
        ],
        defaults: { amount: 3, horizontal: false },
    },
    {
        do: "type_text", group: "input", icon: "T",
        label: { ru: "Напечатать текст", en: "Type text" },
        help: hint({ ru: "Печатает текст в активное окно.", en: "Types the text into the active window." }),
        fields: [{ key: "text", type: "text", label: { ru: "Текст", en: "Text" } }], defaults: { text: "" },
    },

    // ### WEB (browser extension, next version)
    ...([
        ["web_open", "↗", "Открыть ссылку", "Open link", [f.url], { url: "" }],
        ["web_js", "JS", "Выполнить javascript", "Run JavaScript", [{ key: "code", type: "textarea", label: { ru: "Код", en: "Code" } }], { code: "" }],
        ["web_click", "👆", "Клик", "Click", [f.selector], { selector: "" }],
        ["web_focus", "◎", "Фокус", "Focus", [f.selector], { selector: "" }],
        ["web_select", "⛶", "Выбрать", "Select", [f.selector, f.value], { selector: "", value: "" }],
        ["web_open_select", "☝", "Открыть выбор", "Open select", [f.selector], { selector: "" }],
        ["web_get_text", "T", "Получить текст", "Get text", [f.selector, f.saveTo], { selector: "", save_to: "текст" }],
        ["web_popup", "◳", "Открыть всплывающее окно", "Open popup", [f.url], { url: "" }],
        ["web_fetch_text", "⇲", "Получить текст по ссылке", "Get text from URL", [f.url, f.selector, f.saveTo], { url: "", selector: "", save_to: "текст" }],
    ] as [string, string, string, string, StepField[], Record<string, any>][]).map(([d, icon, ru, en, fields, defaults]) => ({
        do: d, group: "web" as GroupId, icon, soon: true, fields, defaults,
        label: { ru, en },
        help: { ru: "Действие на странице в браузере. Нужно расширение браузера Jarvis (появится в следующей версии).", en: "Acts on the page in the browser. Needs the Jarvis browser extension (next version)." },
    })),
]

export const STEP_BY_DO: Record<string, StepDef> = Object.fromEntries(STEPS.map(s => [s.do, s]))

export function stepsOf(group: GroupId): StepDef[] {
    return STEPS.filter(s => s.group === group)
}

export function newStep(def: StepDef): Record<string, any> {
    return { do: def.do, ...JSON.parse(JSON.stringify(def.defaults)) }
}

/** Indentation level for each step of a flat list (blocks open with `block`, close with `end`). */
export function indentLevels(steps: Record<string, any>[]): number[] {
    let depth = 0
    return steps.map(s => {
        if (s.do === "end") depth = Math.max(0, depth - 1)
        const level = s.do === "else" ? Math.max(0, depth - 1) : depth
        if (STEP_BY_DO[s.do]?.block) depth++
        return level
    })
}

/** Quick check of block balance for the editor (the backend validates on save). */
export function blockProblem(steps: Record<string, any>[], lang: Lang): string | null {
    let depth = 0
    for (let i = 0; i < steps.length; i++) {
        const s = steps[i]
        if (STEP_BY_DO[s.do]?.block) depth++
        if (s.do === "end" || s.do === "else") {
            if (depth === 0) {
                return lang === "ru"
                    ? `Шаг ${i + 1}: «${STEP_BY_DO[s.do].label.ru}» без открывающего условия или цикла`
                    : `Step ${i + 1}: “${STEP_BY_DO[s.do].label.en}” without an opening block`
            }
        }
        if (s.do === "end") depth--
    }
    if (depth > 0) {
        return lang === "ru"
            ? `Не закрыто блоков: ${depth}. Добавьте «Конец».`
            : `${depth} block(s) not closed. Add “End”.`
    }
    return null
}

/** One-line summary of a step for the command list. */
export function stepSummary(step: Record<string, any>, lang: Lang): string {
    const def = STEP_BY_DO[step.do]
    if (!def) return step.do
    const values = def.fields
        .map(fl => step[fl.key])
        .filter(v => v !== undefined && v !== "" && !(Array.isArray(v) && v.length === 0))
        .map(v => Array.isArray(v) ? v.join("/") : String(v))
    return values.length ? `${def.label[lang]}: ${values.join(", ")}` : def.label[lang]
}
