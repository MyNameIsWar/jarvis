<script lang="ts">
    import { onMount } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { goto } from "@roxi/routify"
    import { Container } from "@svelteuidev/core"
    import Header from "@/components/Header.svelte"
    import { openSettingsRequest } from "@/stores"

    // tray "Settings": open the settings page, also when the GUI was started for it
    let seen = 0
    $: if ($openSettingsRequest !== seen) {
        seen = $openSettingsRequest
        $goto("/settings")
    }
    onMount(async () => {
        try {
            if (await invoke<boolean>("take_open_settings")) $goto("/settings")
        } catch (e) {
            console.error(e)
        }
    })
</script>

<Container fluid id="wrapper">
    <Header />
    <main>
        <slot></slot>
    </main>
</Container>
