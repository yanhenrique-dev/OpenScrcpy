<script lang="ts">
    import { Play, Square, Monitor, Camera, LayoutGrid, Mic } from '@lucide/svelte';
    import type { AudioStatus, RenderDriverSupport, ScrcpyConfig } from '../lib/types';
    import MirrorPanel from './ControlPanel/MirrorPanel.svelte';
    import CameraPanel from './ControlPanel/CameraPanel.svelte';
    import DesktopPanel from './ControlPanel/DesktopPanel.svelte';
    import MicPanel from './ControlPanel/MicPanel.svelte';
    import { buildRendererOptions } from './ControlPanel/rendererOptions';
    import { handleTabListKeydown } from '../lib/tabs';
    import { t } from '../i18n';

    interface Props {
        config: ScrcpyConfig;
        setConfig: (config: ScrcpyConfig) => void;
        onStart: () => void;
        onStop: () => void;
        isRunning: boolean;
        isStarting?: boolean;
        audioStatus?: AudioStatus;
        onListOptions: (arg: string) => void;
        detectedCameras?: { id: string; name: string }[];
        renderDriverSupport?: RenderDriverSupport;
    }

    let {
        config,
        setConfig,
        onStart,
        onStop,
        isRunning,
        isStarting = false,
        audioStatus = 'off',
        onListOptions,
        detectedCameras = [],
        renderDriverSupport = {
            hostOs: 'unknown',
            supportsRenderDriver: false,
            supportedDrivers: []
        }
    }: Props = $props();

    const captureModes = [
        { id: 'mirror' as const, Icon: Monitor, labelKey: 'controlPanel.screen' },
        { id: 'camera' as const, Icon: Camera, labelKey: 'controlPanel.camera' },
        { id: 'desktop' as const, Icon: LayoutGrid, labelKey: 'controlPanel.desktop' },
        { id: 'mic' as const, Icon: Mic, labelKey: 'controlPanel.microphone' }
    ];
    let captureTabsRef: HTMLDivElement;

    function handleChange<K extends keyof ScrcpyConfig>(field: K, value: ScrcpyConfig[K]) {
        const next: ScrcpyConfig = { ...config, [field]: value };
        // Pure HID only applies while at least one HID input is enabled.
        if (field === 'hidKeyboard' || field === 'hidMouse') {
            if (!next.hidKeyboard && !next.hidMouse) next.otgPure = false;
        }
        setConfig(next);
    }

    function selectCaptureMode(index: number) {
        const mode = captureModes[index];
        if (mode) handleChange('sessionMode', mode.id);
    }

    function handleCaptureTabsKeydown(e: KeyboardEvent) {
        const index = captureModes.findIndex(mode => mode.id === config.sessionMode);
        handleTabListKeydown(e, captureTabsRef, index, selectCaptureMode);
    }

    const rendererOptions = $derived(buildRendererOptions(renderDriverSupport, t('controlPanel.rendererAuto')));
    const startLabel = $derived.by(() => {
        if (config.sessionMode === 'mirror') {
            const pureHid = (config.hidKeyboard || config.hidMouse) && config.otgPure;
            return pureHid ? t('controlPanel.initializeOtg') : t('controlPanel.startMission');
        }
        if (config.sessionMode === 'camera') return t('controlPanel.engageCamera');
        if (config.sessionMode === 'mic') return t('controlPanel.startMicBridge');
        return t('controlPanel.ejectToDesktop');
    });

    const AUDIO_STATUS_LABEL: Record<AudioStatus, string> = {
        ok: 'controlPanel.audioOk',
        warning: 'controlPanel.audioWarning',
        error: 'controlPanel.audioError',
        off: 'controlPanel.audioOff'
    };
    const audioBadge = $derived(
        isRunning && audioStatus !== 'off' ? t(AUDIO_STATUS_LABEL[audioStatus]) : null
    );

</script>

<main class="lg:col-span-6 space-y-4">
    <section class="ds-card p-3">
        <span class="ds-label block" style="color: var(--text-secondary); margin-bottom: 8px">{t('controlPanel.captureSource')}</span>
        <div
            class="ds-tabs"
            role="tablist"
            tabindex="-1"
            aria-label={t('controlPanel.captureSource')}
            bind:this={captureTabsRef}
            onkeydown={handleCaptureTabsKeydown}
        >
            {#each captureModes as mode (mode.id)}
                {@const Icon = mode.Icon}
                {@const selected = config.sessionMode === mode.id}
                <button
                    type="button"
                    role="tab"
                    id="capture-tab-{mode.id}"
                    aria-selected={selected}
                    aria-controls="capture-panel"
                    tabindex={selected ? 0 : -1}
                    data-active={selected}
                    onclick={() => handleChange('sessionMode', mode.id)}
                    class="ds-tab"
                >
                    <Icon size={16} />
                    <span>{t(mode.labelKey)}</span>
                </button>
            {/each}
        </div>
    </section>

    <div
        class="ds-card p-3 space-y-3"
        id="capture-panel"
        role="tabpanel"
        aria-labelledby="capture-tab-{config.sessionMode}"
    >
        <div class="flex justify-between items-center" style="border-bottom: 1px solid var(--border-base); padding-bottom: 8px">
            <h2 class="ds-label ds-strong">{t('controlPanel.engineConfiguration')}</h2>
            <div class="flex gap-1.5">
                {#if config.sessionMode === 'mirror' && (config.hidKeyboard || config.hidMouse) && config.otgPure}
                    <span class="ds-badge">{t('controlPanel.otgOnly')}</span>
                {/if}
                <span class="ds-badge" data-live={isRunning}>{isRunning ? t('controlPanel.active') : t('controlPanel.ready')}</span>
                {#if audioBadge}
                    <span class="ds-badge" data-audio={audioStatus}>{audioBadge}</span>
                {/if}
            </div>
        </div>

        <div class="space-y-2.5">
            {#if config.sessionMode === 'mirror'}
                <MirrorPanel {config} {handleChange} {rendererOptions} />
            {:else if config.sessionMode === 'camera'}
                <CameraPanel
                    {config}
                    {handleChange}
                    {rendererOptions}
                    {detectedCameras}
                    {onListOptions}
                />
            {:else if config.sessionMode === 'desktop'}
                <DesktopPanel {config} {setConfig} {handleChange} {rendererOptions} />
            {:else}
                <MicPanel {config} {handleChange} {isRunning} />
            {/if}
        </div>
    </div>

    <div class="pt-2">
        {#if !isRunning}
            <button
                type="button"
                onclick={onStart}
                disabled={isStarting}
                aria-busy={isStarting}
                class="ds-btn ds-btn-primary w-full"
                style="padding: 12px 16px"
            >
                <span class="flex items-center justify-center gap-3">
                    <Play size={18} />
                    {startLabel}
                </span>
            </button>
        {:else}
            <button type="button" onclick={onStop} class="ds-btn ds-btn-danger w-full" style="padding: 12px 16px">
                <span class="flex items-center justify-center gap-3">
                    <Square size={18} />
                    {t('controlPanel.stopSession')}
                </span>
            </button>
        {/if}
    </div>
</main>
