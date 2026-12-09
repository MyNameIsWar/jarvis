// Jarvis browser bridge: connects to the assistant on ws://127.0.0.1:9713 and runs
// its requests in the active tab. Nothing is sent anywhere else.

const URL = "ws://127.0.0.1:9713"
let ws = null

function connect() {
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return
    try {
        ws = new WebSocket(URL)
    } catch {
        ws = null
        return
    }
    ws.onmessage = async event => {
        let req
        try {
            req = JSON.parse(event.data)
        } catch {
            return
        }
        let reply
        try {
            reply = { id: req.id, ok: true, result: (await handle(req)) ?? null }
        } catch (err) {
            reply = { id: req.id, ok: false, error: String(err && err.message ? err.message : err) }
        }
        if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(reply))
    }
    ws.onclose = () => {
        ws = null
    }
    ws.onerror = () => {}
}

// keep the service worker and the socket alive, reconnect when the assistant restarts
setInterval(() => {
    if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "keepalive" }))
    else connect()
}, 5000)
chrome.alarms.create("jarvis-keepalive", { periodInMinutes: 0.5 })
chrome.alarms.onAlarm.addListener(connect)
chrome.runtime.onStartup.addListener(connect)
chrome.runtime.onInstalled.addListener(connect)
connect()

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg === "status") sendResponse({ connected: !!ws && ws.readyState === WebSocket.OPEN })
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
