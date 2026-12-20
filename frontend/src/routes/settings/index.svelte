<script lang="ts">
    import { onMount } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { goto } from "@roxi/routify"
    import { setTimeout } from "worker-timers"

    import { showInExplorer } from "@/functions"
    import { appInfo, assistantVoice, currentLanguage, translations, translate } from "@/stores"

    import HDivider from "@/components/elements/HDivider.svelte"
    import Footer from "@/components/Footer.svelte"

    import {
        Notification,
        Button,
        Text,
        Tabs,
        Space,
        Alert,
        Input,
        InputWrapper,
        NativeSelect,
        Switch
    } from "@svelteuidev/core"

    import {
        Check,
        Mix,
        Cube,
        Code,
        Gear,
        CrossCircled
    } from "radix-icons-svelte"

    $: t = (key: string) => translate($translations, key)

    interface VoiceMeta {
        id: string
        name: string
        author: string
        languages: string[]
    }

    interface VoiceConfig {
        voice: VoiceMeta
    }
    
    let availableVoices: VoiceMeta[] = []

    async function selectVoice(voiceId: string) {
        voiceVal = voiceId
        
        // play preview sound
        try {
            await invoke("preview_voice", { voiceId })
        } catch (err) {
            console.error("Failed to preview voice:", err)
        }
    }

    // ### STATE
    interface MicrophoneOption {
        label: string
        value: string
    }

    let availableMicrophones: MicrophoneOption[] = []
    let availableVoskModels: { label: string; value: string }[] = []
    let settingsSaved = false
    let saveButtonDisabled = false

    // form values (state vars)
    let voiceVal = ""
    let selectedMicrophone = ""
    let selectedWakeWordEngine = ""
    let selectedVoskModel = ""
    let selectedNoiseSuppression = ""
    let selectedVad = ""
    let gainNormalizerEnabled = false
    let micGain = 100
    let hotkeyEnabled = false
    let hotkey = "ctrl+alt+j"
    let recordingHotkey = false

    // record the hotkey by pressing it (same names as in the command builder)
    function hotkeyKeydown(e: KeyboardEvent) {
        if (!recordingHotkey) return
        e.preventDefault()
        e.stopPropagation()
        const mods = ["Control", "Alt", "Shift", "Meta"]
        if (mods.includes(e.key)) return
        if (e.key === "Escape") { recordingHotkey = false; return }
        const parts: string[] = []
        if (e.ctrlKey) parts.push("ctrl")
        if (e.altKey) parts.push("alt")
        if (e.shiftKey) parts.push("shift")
        if (e.metaKey) parts.push("win")
        let key = e.code
        if (key.startsWith("Key")) key = key.slice(3).toLowerCase()
        else if (key.startsWith("Digit")) key = key.slice(5)
        else if (key.startsWith("Numpad") && /\d$/.test(key)) key = "num" + key.slice(6)
        else if (/^F\d+$/.test(key)) key = key.toLowerCase()
        else {
            const named: Record<string, string> = {
                Space: "space", Enter: "enter", Tab: "tab", Backspace: "backspace", Insert: "insert",
                Delete: "delete", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
                ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Pause: "pause",
                ScrollLock: "scrolllock", CapsLock: "capslock", PrintScreen: "printscreen",
                ContextMenu: "menu", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[",
                BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",",
                Period: ".", Slash: "/",
            }
            key = named[key] ?? ""
        }
        if (!key) return
        parts.push(key)
        hotkey = parts.join("+")
        recordingHotkey = false
    }
    let apiKeyPicovoice = ""
    let apiKeyOpenai = ""
    let aiModel = ""
    let aiBaseUrl = ""

    // ready-made AI services: choosing one fills the server address and the model
    const AI_PROVIDERS = [
        { id: "openrouter", name: "OpenRouter", url: "https://openrouter.ai/api/v1", model: "openrouter/free", keyUrl: "https://openrouter.ai/keys" },
        { id: "polza", name: "Polza AI", url: "https://polza.ai/api/v1", model: "openai/gpt-4o", keyUrl: "https://polza.ai" },
        { id: "openai", name: "OpenAI", url: "https://api.openai.com/v1", model: "gpt-5.4-mini", keyUrl: "https://platform.openai.com/api-keys" },
        { id: "ollama", name: "Ollama", url: "http://localhost:11434/v1", model: "llama3.1", keyUrl: "" },
        { id: "lmstudio", name: "LM Studio", url: "http://localhost:1234/v1", model: "", keyUrl: "" },
    ]
    $: aiProvider = aiBaseUrl.trim() === ""
        ? "openrouter"
        : (AI_PROVIDERS.find(p => p.url === aiBaseUrl.trim().replace(/\/+$/, ""))?.id ?? "custom")
    $: providerInfo = AI_PROVIDERS.find(p => p.id === aiProvider)
    function chooseProvider(id: string) {
        const p = AI_PROVIDERS.find(x => x.id === id)
        if (!p) { aiBaseUrl = aiBaseUrl || "http://"; return }
        aiBaseUrl = p.url
        aiModel = p.model
    }
    let aiFallback = true
    let aiSystemPrompt = ""

    // subscribe to stores
    assistantVoice.subscribe(value => {
        voiceVal = value
    })

    let logFilePath = ""
    appInfo.subscribe(info => {
        logFilePath = info.logFilePath
    })

    // ### FUNCTIONS
    async function saveSettings() {
        saveButtonDisabled = true
        settingsSaved = false

        try {
            await Promise.all([
                invoke("db_write", { key: "assistant_voice", val: voiceVal }),
                invoke("db_write", { key: "selected_microphone", val: selectedMicrophone }),
                invoke("db_write", { key: "selected_wake_word_engine", val: selectedWakeWordEngine }),
                invoke("db_write", { key: "selected_vosk_model", val: selectedVoskModel }),

                invoke("db_write", { key: "noise_suppression", val: selectedNoiseSuppression }),
                invoke("db_write", { key: "vad_backend", val: selectedVad }),
                invoke("db_write", { key: "gain_normalizer", val: gainNormalizerEnabled.toString() }),
                invoke("db_write", { key: "mic_gain", val: String(micGain) }),
                invoke("db_write", { key: "hotkey_enabled", val: hotkeyEnabled.toString() }),
                invoke("db_write", { key: "hotkey", val: hotkey }),

                invoke("db_write", { key: "api_key__picovoice", val: apiKeyPicovoice }),
                invoke("db_write", { key: "api_key__openai", val: apiKeyOpenai }),
                invoke("db_write", { key: "ai_model", val: aiModel }),
                invoke("db_write", { key: "ai_base_url", val: aiBaseUrl }),
                invoke("db_write", { key: "ai_fallback", val: aiFallback.toString() }),
                invoke("db_write", { key: "ai_system_prompt", val: aiSystemPrompt })
            ])

            // update shared store
            assistantVoice.set(voiceVal)
            settingsSaved = true

            // hide alert after 5 seconds
            setTimeout(() => {
                settingsSaved = false
            }, 5000)

            // restart listening with new settings
            // stopListening(() => startListening())
        } catch (err) {
            console.error("failed to save settings:", err)
        }

        setTimeout(() => {
            saveButtonDisabled = false
        }, 1000)
    }

    // ### INIT
    onMount(async () => {
        // load voices
        try {
            const voices = await invoke<VoiceConfig[]>("list_voices")
            availableVoices = voices.map(v => v.voice)
        } catch (err) {
            console.error("Failed to load voices:", err)
            availableVoices = []
        }

        try {
            // load microphones
            const mics = await invoke<string[]>("pv_get_audio_devices")
            availableMicrophones = [
                { label: t('settings-mic-default'), value: "-1" },  // system default
                ...mics.map((name, idx) => ({
                    label: name,
                    value: String(idx)
                }))
            ]

            // load vosk models
            const languageNames: Record<string, string> = {
                us: 'English',
                ru: 'Русский',
                de: 'German',
                fr: 'French',
                es: 'Spanish',
                // ..
            };
            const voskModels = await invoke<{ name: string; language: string; size: string }[]>("list_vosk_models")
            availableVoskModels = voskModels.map(m => ({
                label: `${m.name} (${languageNames[m.language] ?? m.language}, ${m.size})`,
                value: m.name
            }))

            // load settings from db
            const [mic, wakeWord, voskModel,
                   noiseSuppression, vad, gainNormalizer,
                   pico, openai, model, baseUrl, fallback, systemPrompt,
                   gain, hkEnabled, hk] = await Promise.all([
                invoke<string>("db_read", { key: "selected_microphone" }),
                invoke<string>("db_read", { key: "selected_wake_word_engine" }),
                invoke<string>("db_read", { key: "selected_vosk_model" }),

                invoke<string>("db_read", { key: "noise_suppression" }),
                invoke<string>("db_read", { key: "vad_backend" }),
                invoke<string>("db_read", { key: "gain_normalizer" }),

                invoke<string>("db_read", { key: "api_key__picovoice" }),
                invoke<string>("db_read", { key: "api_key__openai" }),
                invoke<string>("db_read", { key: "ai_model" }),
                invoke<string>("db_read", { key: "ai_base_url" }),
                invoke<string>("db_read", { key: "ai_fallback" }),
                invoke<string>("db_read", { key: "ai_system_prompt" }),
                invoke<string>("db_read", { key: "mic_gain" }),
                invoke<string>("db_read", { key: "hotkey_enabled" }),
                invoke<string>("db_read", { key: "hotkey" })
            ])

            micGain = parseInt(gain) || 100
            hotkeyEnabled = hkEnabled === "true"
            hotkey = hk || "ctrl+alt+j"

            selectedMicrophone = mic
            selectedWakeWordEngine = wakeWord
            selectedVoskModel = voskModel
            selectedNoiseSuppression = noiseSuppression
            selectedVad = (vad || "energy").toLowerCase()
            gainNormalizerEnabled = gainNormalizer === "true"
            apiKeyPicovoice = pico
            apiKeyOpenai = openai
            aiModel = model || ""
            aiBaseUrl = baseUrl || ""
            aiFallback = fallback !== "false"
            aiSystemPrompt = systemPrompt || ""
        } catch (err) {
            console.error("failed to load settings:", err)
        }
    })
</script>

<Space h="xl" />

<Button
    color="gray"
    radius="md"
    size="xs"
    uppercase
    on:click={() => showInExplorer(logFilePath)}
>
    {t('settings-open-logs')}
</Button>

<Space h="xl" />

{#if settingsSaved}
    <Notification
        title={t('notification-saved')}
        icon={Check}
        color="teal"
        on:close={() => { settingsSaved = false }}
    />
    <Space h="xl" />
{/if}

<Tabs class="form" color="#8AC832" position="left">
    <Tabs.Tab label={t('settings-general')} icon={Gear}>
        <Space h="sm" />
        <div class="voice-select">
            <label>{t('settings-voice')}</label>
            <p class="description">{t('settings-voice-desc')}</p>
            
            <div class="voice-options">
                {#each availableVoices as voice}
                    <button 
                        type="button"
                        class="voice-option"
                        class:selected={voiceVal === voice.id}
                        on:click={() => selectVoice(voice.id)}
                    >
                        <div class="voice-info">
                            <span class="voice-name">{voice.name}</span>
                            {#if voice.author}
                                <span class="voice-author">by {voice.author}</span>
                            {/if}
                        </div>
                        <div class="voice-languages">
                            {#each voice.languages as lang}
                                <img 
                                    src="/media/flags/{lang.toUpperCase()}.png" 
                                    alt={lang} 
                                    width="20" 
                                    title={lang}
                                />
                            {/each}
                        </div>
                    </button>
                {/each}
                
                {#if availableVoices.length === 0}
                    <p class="no-voices">{t('settings-no-voices')}</p>
                {/if}
            </div>
        </div>
    </Tabs.Tab>

    <Tabs.Tab label={t('settings-devices')} icon={Mix}>
        <Space h="sm" />
        <NativeSelect
            data={availableMicrophones}
            label={t('settings-microphone')}
            description={t('settings-microphone-desc')}
            variant="filled"
            bind:value={selectedMicrophone}
        />

        <Space h="xl" />
        <InputWrapper label={t('settings-mic-gain')}>
            <Text size="sm" color="gray">{t('settings-mic-gain-desc')}</Text>
            <Space h="xs" />
            <div class="gain-row">
                <input type="range" min="25" max="400" step="5" bind:value={micGain} />
                <span class="gain-value">{micGain}%</span>
                {#if micGain !== 100}
                    <button class="link-btn" on:click={() => (micGain = 100)}>{t('settings-mic-gain-reset')}</button>
                {/if}
            </div>
        </InputWrapper>

        <Space h="xl" />
        <InputWrapper label={t('settings-hotkey')}>
            <Text size="sm" color="gray">{t('settings-hotkey-desc')}</Text>
            <Space h="xs" />
            <Switch
                label={hotkeyEnabled ? t('settings-enabled') : t('settings-disabled')}
                bind:checked={hotkeyEnabled}
            />
            {#if hotkeyEnabled}
                <Space h="xs" />
                <div class="gain-row">
                    <button
                        class="hotkey-box"
                        class:recording={recordingHotkey}
                        on:click={() => (recordingHotkey = !recordingHotkey)}
                        on:keydown={hotkeyKeydown}
                        on:blur={() => (recordingHotkey = false)}
                    >
                        {recordingHotkey ? t('settings-hotkey-press') : hotkey}
                    </button>
                </div>
            {/if}
        </InputWrapper>
    </Tabs.Tab>

    <Tabs.Tab label={t('settings-neural-networks')} icon={Cube}>
        <Space h="sm" />
        <NativeSelect
            data={[
                { label: "Rustpotter", value: "Rustpotter" },
                { label: "Vosk", value: "Vosk" },
                { label: "Picovoice Porcupine", value: "Porcupine" }
            ]}
            label={t('settings-wake-word-engine')}
            description={t('settings-wake-word-desc')}
            variant="filled"
            bind:value={selectedWakeWordEngine}
        />

        {#if selectedWakeWordEngine === "Porcupine"}
            <Space h="sm" />
            <Alert title={t('settings-attention')} color="#868E96" variant="outline">
                <Notification
                    title={t('settings-picovoice-warning')}
                    icon={CrossCircled}
                    color="orange"
                    withCloseButton={false}
                >
                    {t('settings-picovoice-waiting')}
                </Notification>
                <Space h="sm" />
                <Text size="sm" color="gray">
                    {t('settings-picovoice-key-desc')}
                    <a href="https://console.picovoice.ai/" target="_blank">Picovoice Console</a>.
                </Text>
                <Space h="sm" />
                <Input
                    icon={Code}
                    placeholder={t('settings-picovoice-key')}
                    variant="filled"
                    autocomplete="off"
                    bind:value={apiKeyPicovoice}
                />
            </Alert>
        {/if}

        <Space h="xl" />
        <InputWrapper label={$currentLanguage === "en" ? "Speech recognition engine" : "Движок распознавания речи"}>
            <Text size="sm" color="gray">
                {$currentLanguage === "en"
                    ? "Both work offline. GigaAM recognizes Russian noticeably better, especially numbers and names; support is coming."
                    : "Оба работают без интернета. GigaAM заметно точнее на русском, особенно на числах и названиях; поддержка в работе."}
            </Text>
            <Space h="xs" />
            <select class="ai-provider" value="vosk">
                <option value="vosk">Vosk</option>
                <option value="gigaam" disabled>GigaAM ({$currentLanguage === "en" ? "soon" : "скоро"})</option>
            </select>
        </InputWrapper>

        <Space h="md" />
        {#key availableVoskModels}
        <NativeSelect
            data={[
                { label: t('settings-auto-detect'), value: "" },
                ...availableVoskModels
            ]}
            label={t('settings-vosk-model')}
            description={t('settings-vosk-model-desc')}
            variant="filled"
            bind:value={selectedVoskModel}
        />
        {/key}

        {#if availableVoskModels.length === 0}
            <Space h="sm" />
            <Alert title={t('settings-models-not-found')} color="orange" variant="outline">
                <Text size="sm" color="gray">
                    {t('settings-models-hint')}
                </Text>
            </Alert>
        {/if}


        <Space h="xl" />
        <NativeSelect
            data={[
                { label: t('settings-disabled'), value: "None" },
                { label: "Nnnoiseless", value: "Nnnoiseless" }
            ]}
            label={t('settings-noise-suppression')}
            description={t('settings-noise-suppression-desc')}
            variant="filled"
            bind:value={selectedNoiseSuppression}
        />

        <Space h="md" />

        <NativeSelect
            data={[
                { label: t('settings-disabled'), value: "none" },
                { label: "Energy", value: "energy" },
                { label: "Nnnoiseless", value: "nnnoiseless" }
            ]}
            label={t('settings-vad')}
            description={t('settings-vad-desc')}
            variant="filled"
            bind:value={selectedVad}
        />

        <Space h="md" />

        <InputWrapper label={t('settings-gain-normalizer')}>
            <Text size="sm" color="gray">
                {t('settings-gain-normalizer-desc')}
            </Text>
            <Space h="xs" />
            <Switch
                label={gainNormalizerEnabled ? t('settings-enabled') : t('settings-disabled')}
                bind:checked={gainNormalizerEnabled}
            />
        </InputWrapper>

        <Space h="xl" />

        <InputWrapper label={t('settings-ai-provider')}>
            <Text size="sm" color="gray">{t('settings-ai-provider-desc')}</Text>
            <Space h="xs" />
            <select class="ai-provider" value={aiProvider} on:change={e => chooseProvider(e.currentTarget.value)}>
                {#each AI_PROVIDERS as p}
                    <option value={p.id}>{p.name}</option>
                {/each}
                <option value="custom">{$currentLanguage === "en" ? "Other" : "Другой"}</option>
            </select>
        </InputWrapper>

        <Space h="md" />

        <InputWrapper label={t('settings-openai-key')}>
            <Text size="sm" color="gray">
                {t('settings-openai-desc')}
                {#if providerInfo?.keyUrl}
                    <a href={providerInfo.keyUrl} target="_blank">{providerInfo.keyUrl.replace("https://", "")}</a>
                {/if}
            </Text>
            <Space h="sm" />
            <Input
                icon={Code}
                type="password"
                placeholder="sk-..."
                variant="filled"
                autocomplete="off"
                bind:value={apiKeyOpenai}
            />
        </InputWrapper>

        <Space h="md" />

        <InputWrapper label={t('settings-ai-fallback')}>
            <Text size="sm" color="gray">{t('settings-ai-fallback-desc')}</Text>
            <Space h="xs" />
            <Switch
                label={aiFallback ? t('settings-enabled') : t('settings-disabled')}
                bind:checked={aiFallback}
            />
        </InputWrapper>

        <Space h="md" />

        <InputWrapper label={t('settings-ai-model')}>
            <Text size="sm" color="gray">{t('settings-ai-model-desc')}</Text>
            <Space h="xs" />
            <Input variant="filled" placeholder="openrouter/free" autocomplete="off" bind:value={aiModel} />
        </InputWrapper>

        <Space h="md" />

        <InputWrapper label={t('settings-ai-base-url')}>
            <Text size="sm" color="gray">{t('settings-ai-base-url-desc')}</Text>
            <Space h="xs" />
            <Input variant="filled" placeholder="https://openrouter.ai/api/v1" autocomplete="off" bind:value={aiBaseUrl} />
        </InputWrapper>

        <Space h="md" />

        <InputWrapper label={t('settings-ai-prompt')}>
            <Text size="sm" color="gray">{t('settings-ai-prompt-desc')}</Text>
            <Space h="xs" />
            <textarea class="ai-prompt" rows="3" bind:value={aiSystemPrompt}></textarea>
        </InputWrapper>
    </Tabs.Tab>
</Tabs>

<Space h="xl" />

<Button
    color="lime"
    radius="md"
    size="sm"
    uppercase
    ripple
    fullSize
    on:click={saveSettings}
    disabled={saveButtonDisabled}
>
    {t('settings-save')}
</Button>

<Space h="sm" />

<Button
    color="gray"
    radius="md"
    size="sm"
    uppercase
    fullSize
    on:click={() => $goto("/")}
>
    {t('settings-back')}
</Button>

<HDivider />
<Footer />

<style lang="scss">
.voice-select {
    margin-bottom: 1rem;
    
    label {
        font-weight: 600;
        font-size: 0.9rem;
        color: #fff;
        display: block;
        margin-bottom: 0.25rem;
    }
    
    .description {
        font-size: 0.75rem;
        color: rgba(255,255,255,0.5);
        margin: 0 0 0.75rem;
        white-space: pre-line;
    }
}

$voice-item-height: 70px;
$voice-item-gap: 0.5rem;
$voice-max-visible: 3;

.voice-options {
    display: flex;
    flex-direction: column;
    gap: $voice-item-gap;
    max-height: $voice-item-height * $voice-max-visible;
    overflow-y: auto;
    
    &::-webkit-scrollbar {
        width: 6px;
    }
    
    &::-webkit-scrollbar-track {
        background: rgba(255, 255, 255, 0.05);
        border-radius: 3px;
    }
    
    &::-webkit-scrollbar-thumb {
        background: rgba(255, 255, 255, 0.2);
        border-radius: 3px;
        
        &:hover {
            background: rgba(255, 255, 255, 0.3);
        }
    }
}

.voice-option {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.75rem 1rem;
    background: rgba(30, 40, 45, 0.8);
    border: 1px solid rgba(255,255,255,0.1);
    border-radius: 8px;
    cursor: pointer;
    transition: all 0.2s ease;
    text-align: left;
    width: 100%;
    
    &:hover {
        background: rgba(40, 55, 60, 0.9);
        border-color: rgba(255,255,255,0.2);
    }
    
    &.selected {
        background: rgba(82, 254, 254, 0.1);
        border-color: rgba(82, 254, 254, 0.4);
    }
}

.voice-info {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.15rem;
}

.voice-name {
    font-size: 0.85rem;
    color: #fff;
    font-weight: 500;
}

.voice-author {
    font-size: 0.7rem;
    color: rgba(255,255,255,0.4);
}

.voice-languages {
    display: flex;
    gap: 0.35rem;
    
    img {
        opacity: 0.8;
        border-radius: 2px;
    }
}

.no-voices {
    font-size: 0.8rem;
    color: rgba(255,255,255,0.4);
    font-style: italic;
}
    .ai-prompt {
        width: 100%;
        box-sizing: border-box;
        background: rgba(0, 0, 0, 0.25);
        color: inherit;
        border: 1px solid rgba(255, 255, 255, 0.1);
        border-radius: 4px;
        padding: 6px 8px;
        font: inherit;
        resize: vertical;
    }
    .ai-provider {
        width: 100%;
        padding: 8px 10px;
        border-radius: 4px;
        border: 1px solid #2c2e33;
        background: #25262b;
        color: #c1c2c5;
        font-size: 14px;
    }

    .gain-row {
        display: flex;
        align-items: center;
        gap: 12px;
        input[type="range"] { flex: 1; accent-color: var(--accent, #3a8ee6); }
    }
    .gain-value { min-width: 48px; text-align: right; color: #c1c2c5; font-size: 14px; }
    .link-btn {
        background: none; border: none; color: #8ab4f8; cursor: pointer; font-size: 13px; padding: 0;
    }
    .hotkey-box {
        min-width: 180px;
        padding: 6px 12px;
        border-radius: 6px;
        border: 1px solid #373a40;
        background: #25262b;
        color: #c1c2c5;
        font-family: monospace;
        font-size: 14px;
        cursor: pointer;
        text-align: left;
        &.recording { border-color: #e03131; color: #ff8787; }
    }
</style>