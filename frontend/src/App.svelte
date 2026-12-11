<script lang="ts">
    import { onMount, onDestroy } from "svelte"
    import { Router } from "@roxi/routify"
    import routes from "../.routify/routes.default.js"
    import { SvelteUIProvider } from "@svelteuidev/core"
    import Events from "./Events.svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { message } from "@tauri-apps/plugin-dialog"

    import {
        loadVoiceSetting,
        loadAppInfo,
        startStatsPolling,
        stopStatsPolling,
        enableIpc,
        disableIpc,
        isJarvisRunning,
        currentLanguage,
        loadTranslations
    } from "@/stores"

    onMount(() => {
        // load static data
        loadVoiceSetting()
        loadAppInfo()

        // start process monitoring
        startStatsPolling(5000)

        // stay connected to the assistant on every page; reconnects when it restarts
        enableIpc()

        // load language
        loadTranslations()
    })

    // as soon as the process appears, connect without waiting for the retry timer
    const unsubscribeRunning = isJarvisRunning.subscribe(running => {
        if (running) enableIpc()
    })

    onDestroy(() => {
        unsubscribeRunning()
        stopStatsPolling()
        disableIpc()
    })

    let restarting = false
    async function restartAssistant() {
        restarting = true
        try {
            await invoke("restart_jarvis_app")
        } catch (e) {
            console.warn("restart", e)
            await message(String(e), { title: "Jarvis", kind: "error" })
        }
        restarting = false
    }
</script>

<SvelteUIProvider themeObserver="dark" withNormalizeCSS withGlobalStyles>
    <Router {routes} />
</SvelteUIProvider>

<Events />

<div class="corner-buttons">
<button
    class="corner-button"
    disabled={restarting}
    title={$currentLanguage === "en" ? "Restart the assistant (also a stuck one)" : "Перезапустить ассистента (даже зависшего)"}
    on:click={restartAssistant}
>🔄 {restarting ? "…" : $currentLanguage === "en" ? "Restart" : "Перезапуск"}</button>
<button
    class="corner-button"
    title={$currentLanguage === "en" ? "Show the live log" : "Показать живой лог"}
    on:click={() => invoke("open_log_terminal").catch(e => console.warn("log", e))}
>📜 {$currentLanguage === "en" ? "Log" : "Лог"}</button>
</div>

<style>
    .corner-buttons {
        position: fixed;
        left: 10px;
        bottom: 10px;
        z-index: 50;
        display: flex;
        gap: 6px;
    }
    .corner-button {
        padding: 3px 9px;
        font-size: 12px;
        color: #8a8d90;
        background: rgba(20, 22, 26, 0.75);
        border: 1px solid #2b2e33;
        border-radius: 6px;
        cursor: pointer;
        opacity: 0.6;
        transition: opacity 0.2s;
    }
    .corner-button:disabled {
        cursor: wait;
    }
    .corner-button:hover {
        opacity: 1;
    }
</style>
