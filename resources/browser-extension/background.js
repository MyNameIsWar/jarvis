// Jarvis browser bridge. Talks to the assistant through native messaging
// (the browser starts jarvis-app.exe as a relay) and falls back to the local
// WebSocket ws://127.0.0.1:9713 when the native host is not registered.
// Nothing is sent anywhere else.

const URL = "ws://127.0.0.1:9713"
const NATIVE_HOST = "io.github.mynameiswar.jarvis"
let ws = null
let port = null
let nativeReady = false // relay is connected to the running assistant
let nativeFailedAt = 0

async function onRequest(text, reply) {
    let req
    try {
        req = typeof text === "string" ? JSON.parse(text) : text
    } catch {
        return
    }
    if (!req || req.id === undefined) {
        if (req && req.type === "native-status") nativeReady = !!req.connected
        return
    }
    let answer
    try {
        answer = { id: req.id, ok: true, result: (await handle(req)) ?? null }
    } catch (err) {
        answer = { id: req.id, ok: false, error: String(err && err.message ? err.message : err) }
    }
    reply(JSON.stringify(answer))
}

function connectNative() {
    if (port) return true
    // retry a missing host only once a minute
    if (nativeFailedAt && Date.now() - nativeFailedAt < 60000) return false
    try {
        port = chrome.runtime.connectNative(NATIVE_HOST)
    } catch {
        port = null
        nativeFailedAt = Date.now()
        return false
    }
    port.onMessage.addListener(msg => onRequest(msg, text => port && port.postMessage(JSON.parse(text))))
    port.onDisconnect.addListener(() => {
        void chrome.runtime.lastError
        port = null
        nativeReady = false
        nativeFailedAt = Date.now()
        connectSocket()
    })
    // the native port is used instead of the socket
    if (ws) {
        try { ws.close() } catch {}
        ws = null
    }
    return true
}

function connectSocket() {
    if (port) return
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return
    try {
        ws = new WebSocket(URL)
    } catch {
        ws = null
        return
    }
    ws.onmessage = event => onRequest(event.data, text => ws && ws.readyState === WebSocket.OPEN && ws.send(text))
    ws.onclose = () => {
        ws = null
    }
    ws.onerror = () => {}
}

function connect() {
    if (!connectNative()) connectSocket()
}

// keep the service worker and the connection alive, reconnect when the assistant restarts
setInterval(() => {
    if (port) port.postMessage({ type: "keepalive" })
    else if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "keepalive" }))
    else connect()
}, 5000)
chrome.alarms.create("jarvis-keepalive", { periodInMinutes: 0.5 })
chrome.alarms.onAlarm.addListener(connect)
chrome.runtime.onStartup.addListener(connect)
chrome.runtime.onInstalled.addListener(connect)
connect()

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg === "status") sendResponse({
        connected: (!!port && nativeReady) || (!!ws && ws.readyState === WebSocket.OPEN),
        native: !!port,
    })
})

async function activeTab() {
    const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true })
    if (!tab) throw new Error("no active tab")
    return tab
}

async function inTab(func, args = [], world = "ISOLATED") {
    const tab = await activeTab()
    const [res] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func, args, world })
    const value = res ? res.result : null
    if (value && typeof value === "object" && value.__error) throw new Error(value.__error)
    return value
}

// ### functions injected into the page (must be self-contained)

function pageClick(selector) {
    const el = document.querySelector(selector)
    if (!el) return { __error: "element not found: " + selector }
    el.scrollIntoView({ block: "center" })
    el.click()
    return true
}

function pageFocus(selector) {
    const el = document.querySelector(selector)
    if (!el) return { __error: "element not found: " + selector }
    el.scrollIntoView({ block: "center" })
    el.focus()
    return true
}

function pageSelect(selector, value) {
    const el = document.querySelector(selector)
    if (!el) return { __error: "element not found: " + selector }
    const fire = () => {
        el.dispatchEvent(new Event("input", { bubbles: true }))
        el.dispatchEvent(new Event("change", { bubbles: true }))
    }
    if (el.tagName === "SELECT") {
        const v = String(value).toLowerCase()
        const opt = Array.from(el.options).find(o => o.value.toLowerCase() === v || o.text.trim().toLowerCase() === v)
            || Array.from(el.options).find(o => o.text.toLowerCase().includes(v))
        if (!opt) return { __error: "no option “" + value + "” in " + selector }
        el.value = opt.value
        fire()
        return opt.text
    }
    if ("value" in el) {
        el.focus()
        el.value = value
        fire()
        return true
    }
    if (el.isContentEditable) {
        el.focus()
        el.textContent = value
        fire()
        return true
    }
    return { __error: "cannot set a value on " + selector }
}

function pageOpenSelect(selector) {
    const el = document.querySelector(selector)
    if (!el) return { __error: "element not found: " + selector }
    el.focus()
    try {
        if (typeof el.showPicker === "function") el.showPicker()
        else el.click()
    } catch {
        el.click()
    }
    return true
}

function pageGetText(selector) {
    const el = document.querySelector(selector)
    if (!el) return { __error: "element not found: " + selector }
    return ("value" in el && el.tagName !== "BUTTON" ? el.value : el.innerText || el.textContent || "").trim()
}

function pageSelection() {
    return String(window.getSelection ? window.getSelection() : "")
}

function pageRunJs(code) {
    // runs in the page itself; sites with a strict Content-Security-Policy may block it
    try {
        return Promise.resolve(new Function(code)())
            .then(v => (v === undefined || v === null ? "" : typeof v === "object" ? JSON.stringify(v) : String(v)))
            .catch(e => ({ __error: String(e) }))
    } catch (e) {
        return { __error: String(e) }
    }
}

// ### requests from the assistant

async function handle(req) {
    switch (req.action) {
        case "state": {
            const tab = await activeTab()
            let selection = ""
            try {
                selection = (await inTab(pageSelection)) || ""
            } catch {
                // chrome:// pages and the web store cannot be scripted
            }
            return { url: tab.url || "", title: tab.title || "", selection }
        }
        case "open":
            await chrome.tabs.create({ url: req.url })
            return true
        case "popup":
            await chrome.windows.create({ url: req.url, type: "popup", width: 900, height: 700 })
            return true
        case "js":
            return inTab(pageRunJs, [req.code], "MAIN")
        case "click":
            return inTab(pageClick, [req.selector])
        case "focus":
            return inTab(pageFocus, [req.selector])
        case "select":
            return inTab(pageSelect, [req.selector, req.value ?? ""])
        case "open_select":
            return inTab(pageOpenSelect, [req.selector])
        case "get_text":
            return inTab(pageGetText, [req.selector])
        default:
            throw new Error("unknown action: " + req.action)
    }
}
