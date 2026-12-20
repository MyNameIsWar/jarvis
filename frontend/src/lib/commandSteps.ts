// Catalog of command builder steps: menus, labels, fields and help texts.
// Step objects match the Rust `Step` enum (crates/jarvis-core/src/commands/steps.rs).

export type Lang = "ru" | "en"
export type L10n = { ru: string; en: string }

export type FieldType = "text" | "textarea" | "number" | "bool" | "select" | "list" | "optbool" | "hotkey"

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

const EXT_RU = " Нужно расширение браузера Jarvis."
const EXT_EN = " Needs the Jarvis browser extension."
const SEL_RU = " Селектор CSS: #id, .class, button[name=go] (правый клик → «Просмотреть код» → «Копировать селектор»)."
const SEL_EN = " CSS selector: #id, .class, button[name=go] (right click → Inspect → Copy selector)."
const WEB_HELP: Record<string, { ru: string; en: string }> = {
    default: { ru: "Действие на странице в браузере." + EXT_RU, en: "Acts on the page in the browser." + EXT_EN },
    web_open: { ru: "Открывает ссылку в новой вкладке. Без расширения откроет браузер по умолчанию.", en: "Opens the link in a new tab. Without the extension uses the default browser." },
    web_popup: { ru: "Открывает ссылку в небольшом отдельном окне без вкладок.", en: "Opens the link in a small separate window without tabs." },
    web_js: { ru: "Выполняет JavaScript на активной вкладке; результат (return) попадает в переменную {результат}. Сайты со строгой политикой безопасности могут запретить это." + EXT_RU, en: "Runs JavaScript in the active tab; the returned value goes to {результат}. Sites with a strict security policy may block it." + EXT_EN },
    web_click: { ru: "Нажимает на элемент страницы." + SEL_RU + EXT_RU, en: "Clicks an element on the page." + SEL_EN + EXT_EN },
    web_focus: { ru: "Ставит курсор в поле или на элемент, после этого можно «Ввести текст»." + SEL_RU + EXT_RU, en: "Focuses a field or element, e.g. before “Type text”." + SEL_EN + EXT_EN },
    web_select: { ru: "Выбирает пункт выпадающего списка по значению или тексту, либо вписывает значение в поле." + SEL_RU + EXT_RU, en: "Picks a dropdown option by value or text, or fills a field." + SEL_EN + EXT_EN },
    web_open_select: { ru: "Раскрывает выпадающий список, календарь или выбор цвета." + SEL_RU + EXT_RU, en: "Opens a dropdown, date or color picker." + SEL_EN + EXT_EN },
    web_get_text: { ru: "Сохраняет текст элемента в переменную, например чтобы потом «Сказать» его." + SEL_RU + EXT_RU, en: "Saves an element's text to a variable, e.g. to “Say” it later." + SEL_EN + EXT_EN },
    web_fetch_text: { ru: "Скачивает страницу без браузера и сохраняет её текст в переменную. Селектор CSS выбирает часть страницы, без него берётся весь текст. Расширение не нужно, но страницы, которые строятся скриптами, могут прийти пустыми.", en: "Downloads the page without a browser and saves its text. A CSS selector picks a part, otherwise the whole text. No extension needed, but script-built pages may come back empty." },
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
        do: "if_site_open", group: "conditions", icon: "{", block: true,
        label: { ru: "Если открыт вебсайт", en: "If website is open" },
        help: { ru: "Проверяет адрес активной вкладки браузера: достаточно части адреса, например youtube.com. Нужно расширение браузера Jarvis.", en: "Checks the URL of the active browser tab; a part like youtube.com is enough. Needs the Jarvis browser extension." },
        fields: [{ key: "sites", type: "list", label: { ru: "Сайты", en: "Sites" }, placeholder: "youtube.com/vk.com" }], defaults: { sites: [] },
    },
    {
        do: "if_site_selection", group: "conditions", icon: "{", block: true,
        label: { ru: "Если на сайте выделено", en: "If text is selected on site" },
        help: { ru: "Выполняет блок, если на странице выделен текст. Сам текст попадает в переменную {выделение}. Нужно расширение браузера Jarvis.", en: "Runs the block if text is selected on the page; the text goes to the {выделение} variable. Needs the Jarvis browser extension." },
        fields: [], defaults: {},
    },
    {
        do: "if_text", group: "conditions", icon: "{", block: true,
        label: { ru: "Если в окне есть надпись", en: "If window shows text" },
        help: { ru: "Выполняет блок, если в окне программы есть кнопка, надпись или пункт с таким текстом (достаточно части). Без программы проверяется активное окно.", en: "Runs the block if the program's window has a button, label or item with this text (a part is enough). Without a program, the active window is checked." },
        fields: [
            { key: "text", type: "text", label: { ru: "Надпись", en: "Text" }, placeholder: "Готово" },
            { key: "process", type: "text", label: { ru: "Окно программы", en: "Program window" }, placeholder: "notepad.exe" },
        ], defaults: { text: "", process: "" },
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
        do: "clock", group: "utilities", icon: "⏰",
        label: { ru: "Время, таймер, будильник", en: "Time, timer, alarm" },
        help: {
            ru: "Говорит время или дату, ставит таймер («пять минут», «полтора часа»), будильник («в семь утра», «половина восьмого»), напоминание («через 10 минут выключить чайник», «в 7 вечера позвонить маме»), управляет секундомером. В «Значение» обычно ставится переменная из фразы, например {время}. Таймеры живут, пока запущен ассистент.",
            en: "Says the time or date, sets a timer (“five minutes”), an alarm (“at 7 am”), a reminder (“in 10 minutes turn off the kettle”), runs the stopwatch. “Value” is usually a variable from the phrase, e.g. {время}. Timers live while the assistant runs.",
        },
        fields: [
            {
                key: "action", type: "select", label: { ru: "Что сделать", en: "Action" }, options: [
                    { value: "say_time", label: { ru: "сказать время", en: "say the time" } },
                    { value: "say_date", label: { ru: "сказать дату", en: "say the date" } },
                    { value: "timer", label: { ru: "таймер", en: "timer" } },
                    { value: "alarm", label: { ru: "будильник", en: "alarm" } },
                    { value: "remind", label: { ru: "напоминание", en: "reminder" } },
                    { value: "timers_list", label: { ru: "какие таймеры стоят", en: "list timers" } },
                    { value: "timers_cancel", label: { ru: "отменить все таймеры", en: "cancel all timers" } },
                    { value: "stopwatch_start", label: { ru: "запустить секундомер", en: "start stopwatch" } },
                    { value: "stopwatch_say", label: { ru: "сколько на секундомере", en: "read stopwatch" } },
                    { value: "stopwatch_stop", label: { ru: "остановить секундомер", en: "stop stopwatch" } },
                ],
            },
            { key: "value", type: "text", label: { ru: "Значение", en: "Value" }, placeholder: "{время}" },
            { key: "text", type: "text", label: { ru: "Что сказать по сигналу", en: "Say when it goes off" }, placeholder: "" },
        ], defaults: { action: "say_time", value: "", text: "" },
    },
    {
        do: "wait_text", group: "utilities", icon: "⏳",
        label: { ru: "Ждать надпись в окне", en: "Wait for text in window" },
        help: { ru: "Ждёт, пока в окне программы появится кнопка или надпись с таким текстом (достаточно части), и только потом идёт дальше. Если за отведённое время не появилась, команда останавливается. Без программы смотрит в активное окно.", en: "Waits until the program's window shows a button or label with this text (a part is enough), then goes on. If it does not appear in time, the command stops. Without a program, the active window is watched." },
        fields: [
            { key: "text", type: "text", label: { ru: "Надпись", en: "Text" }, placeholder: "Готово" },
            { key: "process", type: "text", label: { ru: "Окно программы", en: "Program window" }, placeholder: "notepad.exe" },
            { key: "timeout_ms", type: "number", label: { ru: "Ждать не дольше, мс", en: "Timeout, ms" } },
        ], defaults: { text: "", process: "", timeout_ms: 10000 },
    },
    {
        do: "wait_phrase", group: "utilities", icon: "⏭",
        label: { ru: "Подождать следующую фразу", en: "Wait for next phrase" },
        help: { ru: "Ждёт, пока вы скажете следующую фразу (без слова «Джарвис»), и сохраняет её в переменную. Если никто ничего не сказал, переменная будет пустой.", en: "Waits for your next phrase (no wake word needed) and saves it to a variable. Empty if nothing was said in time." },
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
        do: "ask_ai", group: "utilities", icon: "✦",
        label: { ru: "Спросить ИИ", en: "Ask AI" },
        help: hint({
            ru: "Отправляет вопрос в ChatGPT (или другой сервис из настроек) и сохраняет ответ в переменную. В вопрос можно вставлять переменные, например: «Переведи на английский: {текст}». Нужен ключ OpenAI в настройках.",
            en: "Sends the question to ChatGPT (or the server from Settings) and saves the answer. Variables work inside, e.g. “Translate to Russian: {text}”. Needs an OpenAI key in Settings.",
        }),
        fields: [
            { key: "prompt", type: "textarea", label: { ru: "Вопрос", en: "Question" }, placeholder: "{фраза}" },
            f.saveTo,
            { key: "say", type: "bool", label: { ru: "Сразу зачитать", en: "Read aloud" } },
        ],
        defaults: { prompt: "", save_to: "ответ", say: true },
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
        help: { ru: "Клавиши через «+»: ctrl+shift+esc, win+d, alt+f4, f5, enter, playpause. Несколько нажатий подряд через запятую: down,down,enter. Кнопка ⏺ записывает сочетание: нажмите её, потом нужные клавиши.", en: "Keys joined with “+”: ctrl+shift+esc, win+d, alt+f4, f5, enter, playpause. Several presses in a row are separated by commas: down,down,enter. The ⏺ button records a shortcut: click it, then press the keys." },
        fields: [
            { key: "combo", type: "hotkey", label: { ru: "Клавиши", en: "Keys" }, placeholder: "ctrl+c" },
            {
                key: "mode", type: "select", label: { ru: "Как нажать", en: "How" }, options: [
                    { value: "", label: { ru: "нажать и отпустить", en: "press and release" } },
                    { value: "down", label: { ru: "зажать", en: "hold down" } },
                    { value: "up", label: { ru: "отпустить", en: "release" } },
                ],
            },
        ], defaults: { combo: "", mode: "" },
    },
    {
        do: "aim_cursor", group: "input", icon: "🎯",
        label: { ru: "Прицелить курсор", en: "Aim cursor" },
        help: { ru: "Показывает сетку 3×3 с цифрами. Называйте цифры, например «пять» или «семь три», и курсор приближается к нужной точке. «Назад» отменяет шаг, «клик», «двойной» и «правый» нажимают, «готово» оставляет курсор, «отмена» возвращает его.", en: "Shows a numbered 3×3 grid. Say digits (“five”, “seven three”) to zoom in. “Back” undoes, “click”, “double” and “right” click, “done” keeps the cursor, “cancel” puts it back." },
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
        do: "hover_element", group: "input", icon: "🔍",
        label: { ru: "Навести курсор на элемент", en: "Hover over element" },
        help: { ru: "Находит кнопку, ссылку или пункт меню в активном окне по видимому названию и наводит на него курсор. Дальше можно добавить «Клик мышью».", en: "Finds a button, link or menu item in the active window by its visible name and moves the cursor there. Add “Mouse click” after it to press." },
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
        do: d, group: "web" as GroupId, icon, fields, defaults,
        label: { ru, en },
        help: WEB_HELP[d] || WEB_HELP.default,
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

// ### hotkey recording (KeyboardEvent.code -> names understood by the runner)
const CODE_NAMES: Record<string, string> = {
    Enter: "enter", NumpadEnter: "enter", Escape: "esc", Tab: "tab", Space: "space", Backspace: "backspace",
    Delete: "delete", Insert: "insert", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
    ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
    CapsLock: "capslock", ContextMenu: "menu", Pause: "pause", ScrollLock: "scrolllock", NumLock: "numlock",
    PrintScreen: "printscreen",
    Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'",
    Comma: "comma", Period: ".", Slash: "/", Backquote: "`", IntlBackslash: "\\",
    NumpadMultiply: "multiply", NumpadAdd: "add", NumpadSubtract: "subtract", NumpadDecimal: "decimal", NumpadDivide: "divide",
    MediaPlayPause: "playpause", MediaTrackNext: "next", MediaTrackPrevious: "prev", MediaStop: "stop",
    AudioVolumeUp: "volumeup", AudioVolumeDown: "volumedown", AudioVolumeMute: "mute",
}

const MODIFIER_CODES: Record<string, string> = {
    ControlLeft: "ctrl", ControlRight: "ctrl", ShiftLeft: "shift", ShiftRight: "shift",
    AltLeft: "alt", AltRight: "alt", MetaLeft: "win", MetaRight: "win",
}

/** Name of the pressed key for the "keys" step, or "" for modifiers and unknown keys. */
export function keyName(code: string): string {
    if (MODIFIER_CODES[code]) return ""
    if (CODE_NAMES[code]) return CODE_NAMES[code]
    let m = /^Key([A-Z])$/.exec(code)
    if (m) return m[1].toLowerCase()
    m = /^Digit([0-9])$/.exec(code)
    if (m) return m[1]
    m = /^Numpad([0-9])$/.exec(code)
    if (m) return "num" + m[1]
    m = /^F([0-9]{1,2})$/.exec(code)
    if (m) return "f" + m[1]
    return ""
}

export function modifierName(code: string): string {
    return MODIFIER_CODES[code] ?? ""
}

/** "ctrl+shift+t" from the modifiers held during the event and the main key. */
export function comboOf(e: KeyboardEvent, main: string): string {
    const parts: string[] = []
    if (e.ctrlKey) parts.push("ctrl")
    if (e.shiftKey) parts.push("shift")
    if (e.altKey) parts.push("alt")
    if (e.metaKey) parts.push("win")
    if (main) parts.push(main)
    return parts.join("+")
}
