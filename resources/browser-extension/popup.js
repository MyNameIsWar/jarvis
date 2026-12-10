const ru = navigator.language.startsWith("ru")
chrome.runtime.sendMessage("status", res => {
    const ok = res && res.connected
    document.getElementById("status").className = ok ? "ok" : ""
    document.getElementById("text").textContent = ok
        ? (ru ? "Связь с Jarvis есть" : "Connected to Jarvis") + (res.native ? " (Native Messaging)" : "")
        : (ru ? "Jarvis не запущен" : "Jarvis is not running")
    document.getElementById("hint").textContent = ok
        ? (ru ? "Веб-команды конструктора работают в активной вкладке." : "Builder web commands act on the active tab.")
        : (ru ? "Запустите ассистента, расширение подключится само." : "Start the assistant; the extension reconnects by itself.")
})
