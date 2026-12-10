<script context="module" lang="ts">
    // the assistant starts by itself once per GUI session
    let autoStartTried = false
</script>

<script lang="ts">
    import { onMount, onDestroy } from "svelte"
    import { invoke } from "@tauri-apps/api/core"

    import SearchBar from "@/components/elements/SearchBar.svelte"
    import ArcReactor from "@/components/elements/ArcReactor.svelte"
    import HDivider from "@/components/elements/HDivider.svelte"
    import Stats from "@/components/elements/Stats.svelte"
    import Footer from "@/components/Footer.svelte"
    
    import {
        isJarvisRunning,
        updateJarvisStats,
        enableIpc,
        disableIpc,
        translate,
        translations,
        lastAiAnswer
    } from "@/stores"

    $: t = (key: string) => translate($translations, key)

    let processRunning = false
    let launching = false
    let launchError = ""
    let wasRunning = false  // track previous state

    isJarvisRunning.subscribe((value) => {
        processRunning = value
        if (value) {
            enableIpc()
            wasRunning = true
        } else if (wasRunning) {
            // only disable if it was running before
            disableIpc()
            wasRunning = false
        }
    })

    onMount(async () => {
        await updateJarvisStats()
        if (!processRunning && !autoStartTried) {
            autoStartTried = true
            runAssistant()
        }
    })

    onDestroy(() => {
        disableIpc()
    })

    async function runAssistant() {
        launching = true
        launchError = ""
        try {
            await invoke("run_jarvis_app")
            setTimeout(async () => {
                await updateJarvisStats()
                launching = false
            }, 2500)
        } catch (err) {
            console.error("Failed to run jarvis-app:", err)
            launchError = String(err)
            launching = false
        }
    }
</script>

<div class="app-container assist-page">

    <div class="search search-section">
        <HDivider />
        <SearchBar />
    </div>

    <div class="reactor-section">
        <div class="reactor-wrapper" class:dimmed={!processRunning}>
            <ArcReactor />
        </div>
        
        {#if !processRunning}
            <div class="offline-badge">
                <span class="offline-icon">{launching ? "⟳" : "⚠"}</span>
                <span class="offline-text">{launching ? t('btn-starting') : t('assistant-not-running')}</span>
            </div>
            {#if !launching}
                <!-- only shown when the automatic start failed or the assistant was closed -->
                <button class="start-button" on:click={runAssistant}>{launchError ? t('btn-retry') : t('btn-start')}</button>
            {/if}
            {#if launchError}
                <pre class="launch-error">{launchError}</pre>
            {/if}
        {:else if $lastAiAnswer}
            <div class="ai-answer" title={$lastAiAnswer.question}>
                <small>{$lastAiAnswer.question}</small>
                <p>{$lastAiAnswer.text}</p>
            </div>
        {/if}
    </div>

    <HDivider noMargin />
    <Stats />
    <Footer />
</div>