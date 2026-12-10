<script lang="ts">
    import { onMount, onDestroy } from "svelte"
    import { Router } from "@roxi/routify"
    import routes from "../.routify/routes.default.js"
    import { SvelteUIProvider } from "@svelteuidev/core"
    import Events from "./Events.svelte"

    import {
        loadVoiceSetting,
        loadAppInfo,
        startStatsPolling,
        stopStatsPolling,
        enableIpc,
        disableIpc,
        isJarvisRunning,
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
</script>

<SvelteUIProvider themeObserver="dark" withNormalizeCSS withGlobalStyles>
    <Router {routes} />
</SvelteUIProvider>

<Events />
