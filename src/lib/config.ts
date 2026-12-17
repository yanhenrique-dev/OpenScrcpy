import { MIRROR_AUDIO_SOURCES } from './types';
import type {
    MicSource,
    MirrorAudioSource,
    ScrcpyConfig,
    SessionMode
} from './types';

export const DEFAULT_CONFIG: ScrcpyConfig = {
    device: '',
    sessionMode: 'mirror',
    bitrate: 8,
    fps: undefined,
    stayAwake: false,
    turnOff: false,
    audioEnabled: true,
    audioCodec: 'auto',
    mirrorAudioSource: 'output',
    audioDup: false,
    requireAudio: false,
    alwaysOnTop: false,
    res: '0',
    recordPath: '',
    vdWidth: 1920,
    vdHeight: 1080,
    vdDpi: 420,
    vdName: '',
    aspectRatioLock: true,
    hidKeyboard: false,
    hidMouse: false,
    flexDisplay: false,
    cameraTorch: false,
    cameraZoom: 1.0,
    cameraMicSink: false,
    micSetDefaultSource: false,
    backgroundColor: '',
    keepActive: false,
    vsync: true,
    rememberWindowPosition: true,
    ignoreVideoEncoderConstraints: false
};

const SESSION_MODES: SessionMode[] = ['mirror', 'camera', 'desktop', 'mic'];
const VIDEO_CODECS = ['h264', 'h265', 'av1'] as const;
const AUDIO_CODECS = ['auto', 'opus', 'aac', 'flac', 'raw'] as const;
const MIC_SOURCES = ['mic', 'mic-voice-communication'] as const;
const MIC_CODECS = ['opus', 'aac'] as const;
const ROTATIONS = ['0', '90', '180', '270'] as const;
const CAMERA_FACINGS = ['front', 'back', 'external'] as const;
const RESOLUTIONS = ['0', '3840', '2560', '1920', '1600', '1280', '1024', '800'] as const;
const RENDER_DRIVERS = [
    'auto',
    'direct3d',
    'opengl',
    'opengles2',
    'opengles',
    'metal',
    'software',
    'vulkan'
] as const;

const CAMERA_AR_MAX_LEN = 16;
const VIRTUAL_DISPLAY_NAME_MAX_CHARS = 64;

function isPositiveU32(value: string): boolean {
    if (!/^\d+$/.test(value)) return false;
    const parsed = Number(value);
    return Number.isInteger(parsed) && parsed > 0 && parsed <= 0xffffffff;
}

/** Mirrors `validate::is_ratio_or_decimal` in Rust. */
export function isValidCameraAr(value: string): boolean {
    if (value === '0' || value === 'sensor') return true;
    if (value.length === 0 || value.length > CAMERA_AR_MAX_LEN) return false;
    const colon = value.indexOf(':');
    if (colon >= 0) {
        const num = value.slice(0, colon);
        const den = value.slice(colon + 1);
        if (den.includes(':')) return false;
        return isPositiveU32(num) && isPositiveU32(den);
    }
    const parts = value.split('.');
    if (parts.length !== 2) return false;
    const [int, frac] = parts;
    if (!/^\d+$/.test(int) || !/^\d+$/.test(frac)) return false;
    const parsed = Number(value);
    return Number.isFinite(parsed) && parsed > 0;
}

/** scrcpy accepts `#RGB` or `#RRGGBB`; empty means the scrcpy default. */
export function isValidBackgroundColor(value: string | undefined): boolean {
    const trimmed = (value ?? '').trim();
    return /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(trimmed);
}

export function normalizeBackgroundColor(value: string | undefined): string {
    const trimmed = (value ?? '').trim();
    return isValidBackgroundColor(trimmed) ? trimmed : '';
}

/** Normalize the display name like the Rust validator: strip control chars
 *  (C0, DEL and C1) and cap at 64 Unicode code points. */
export function normalizeVirtualDisplayName(value: string | undefined): string {
    const cleaned = (value ?? '')
        .replace(/[\u0000-\u001f\u007f-\u009f]/g, '')
        .trim();
    return Array.from(cleaned).slice(0, VIRTUAL_DISPLAY_NAME_MAX_CHARS).join('');
}

// Persisted config is a trust boundary: localStorage can be stale or edited.
// These lists keep the runtime shape of the config aligned with its type, so
// an invalid entry cannot reach Svelte bindings or the Tauri command payload.
const BOOLEAN_FIELDS = [
    'stayAwake',
    'turnOff',
    'audioEnabled',
    'audioDup',
    'requireAudio',
    'alwaysOnTop',
    'fullscreen',
    'borderless',
    'record',
    'otgPure',
    'cameraHighSpeed',
    'cameraTorch',
    'cameraMicSink',
    'hidKeyboard',
    'hidMouse',
    'flexDisplay',
    'keepActive',
    'vsync',
    'rememberWindowPosition',
    'ignoreVideoEncoderConstraints',
    'aspectRatioLock',
    'micDenoise',
    'micSetDefaultSource'
] as const;

const NUMBER_FIELDS = [
    'bitrate',
    'fps',
    'vdWidth',
    'vdHeight',
    'vdDpi',
    'cameraZoom',
    'micBitrate',
    'windowX',
    'windowY'
] as const;

const STRING_FIELDS = [
    'device',
    'recordPath',
    'scrcpyPath',
    'cameraId',
    'cameraAr',
    'vdName',
    'backgroundColor',
    'res',
    'renderDriver',
    'codec'
] as const;

const VD_WIDTH_RANGE = { min: 160, max: 7680 };
const VD_HEIGHT_RANGE = { min: 120, max: 4320 };
const VD_DPI_RANGE = { min: 72, max: 1000 };
const MIC_BITRATE_RANGE = { min: 32, max: 256 };
const CAMERA_ZOOM_RANGE = { min: 1, max: 10 };

function resetInvalidFields<K extends keyof ScrcpyConfig>(
    config: ScrcpyConfig,
    input: Partial<ScrcpyConfig>,
    fields: readonly K[],
    isValid: (value: unknown) => boolean
): void {
    for (const field of fields) {
        if (!Object.prototype.hasOwnProperty.call(input, field)) continue;
        if (!isValid(input[field])) config[field] = DEFAULT_CONFIG[field];
    }
}

/** Persisted config is a trust boundary: localStorage can be stale or edited.
 *  Normalize enums before the value reaches the store/backend. */
export function normalizeConfig(raw: Partial<ScrcpyConfig> | null): ScrcpyConfig {
    const input =
        raw && typeof raw === 'object' && !Array.isArray(raw) ? raw : {};
    const config: ScrcpyConfig = { ...DEFAULT_CONFIG, ...input };

    resetInvalidFields(config, input, BOOLEAN_FIELDS, value => typeof value === 'boolean');
    resetInvalidFields(
        config,
        input,
        NUMBER_FIELDS,
        value => typeof value === 'number' && Number.isFinite(value)
    );
    resetInvalidFields(config, input, STRING_FIELDS, value => typeof value === 'string');

    if (!SESSION_MODES.includes(config.sessionMode)) config.sessionMode = 'mirror';
    if (!config.audioCodec || !AUDIO_CODECS.includes(config.audioCodec)) config.audioCodec = 'auto';
    if (!MIRROR_AUDIO_SOURCES.includes(config.mirrorAudioSource as MirrorAudioSource)) {
        config.mirrorAudioSource = 'output';
    }
    // --audio-dup is only valid with --audio-source=playback.
    if (config.mirrorAudioSource !== 'playback') config.audioDup = false;

    // Older builds persisted "voice-communication"; the raw value can be any
    // string because localStorage is not typed.
    const rawMicSource = (input as { micSource?: unknown }).micSource;
    if (rawMicSource === 'voice-communication') config.micSource = 'mic-voice-communication';
    else if (rawMicSource !== undefined && !MIC_SOURCES.includes(rawMicSource as MicSource)) {
        config.micSource = 'mic';
    }
    if (config.micCodec !== undefined && !MIC_CODECS.includes(config.micCodec)) {
        config.micCodec = 'opus';
    }
    if (config.rotation !== undefined && !ROTATIONS.includes(config.rotation)) {
        config.rotation = '0';
    }
    if (
        config.codec !== undefined &&
        !VIDEO_CODECS.includes(config.codec as (typeof VIDEO_CODECS)[number])
    ) {
        config.codec = undefined;
    }
    if (
        config.cameraFacing !== undefined &&
        (!config.cameraFacing || !CAMERA_FACINGS.includes(config.cameraFacing))
    ) {
        config.cameraFacing = undefined;
    }
    if (config.cameraAr !== undefined) {
        config.cameraAr = config.cameraAr.trim();
        if (!isValidCameraAr(config.cameraAr)) config.cameraAr = undefined;
    }
    if (config.cameraId !== undefined) {
        config.cameraId = config.cameraId.trim();
        if (config.cameraId && !/^[A-Za-z0-9_.:-]{1,128}$/.test(config.cameraId)) {
            config.cameraId = undefined;
        }
    }
    if (!config.res || !RESOLUTIONS.includes(config.res as (typeof RESOLUTIONS)[number])) {
        config.res = '0';
    }
    config.backgroundColor = normalizeBackgroundColor(config.backgroundColor);
    if (config.renderDriver !== undefined) {
        config.renderDriver = config.renderDriver.trim();
        if (
            !config.renderDriver ||
            config.renderDriver === 'auto' ||
            !RENDER_DRIVERS.includes(config.renderDriver as (typeof RENDER_DRIVERS)[number])
        ) {
            config.renderDriver = undefined;
        }
    }
    config.vdName = normalizeVirtualDisplayName(config.vdName);
    // Pure HID only makes sense while an HID device is enabled.
    if (config.otgPure && !config.hidKeyboard && !config.hidMouse) config.otgPure = false;
    if (
        !Number.isInteger(config.vdWidth) ||
        !config.vdWidth ||
        config.vdWidth < VD_WIDTH_RANGE.min ||
        config.vdWidth > VD_WIDTH_RANGE.max
    ) {
        config.vdWidth = DEFAULT_CONFIG.vdWidth;
    }
    if (
        !Number.isInteger(config.vdHeight) ||
        !config.vdHeight ||
        config.vdHeight < VD_HEIGHT_RANGE.min ||
        config.vdHeight > VD_HEIGHT_RANGE.max
    ) {
        config.vdHeight = DEFAULT_CONFIG.vdHeight;
    }
    if (
        !Number.isInteger(config.vdDpi) ||
        !config.vdDpi ||
        config.vdDpi < VD_DPI_RANGE.min ||
        config.vdDpi > VD_DPI_RANGE.max
    ) {
        config.vdDpi = DEFAULT_CONFIG.vdDpi;
    }
    if (
        config.micBitrate !== undefined &&
        (!Number.isInteger(config.micBitrate) ||
            config.micBitrate < MIC_BITRATE_RANGE.min ||
            config.micBitrate > MIC_BITRATE_RANGE.max)
    ) {
        config.micBitrate = undefined;
    }
    if (
        config.cameraZoom !== undefined &&
        (!Number.isFinite(config.cameraZoom) ||
            config.cameraZoom < CAMERA_ZOOM_RANGE.min ||
            config.cameraZoom > CAMERA_ZOOM_RANGE.max)
    ) {
        config.cameraZoom = 1.0;
    }
    return config;
}
