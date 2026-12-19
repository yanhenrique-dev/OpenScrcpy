import { beforeEach, describe, expect, it } from 'vitest';
import { scrcpy, DEFAULT_CONFIG, normalizeConfig } from '../scrcpy.svelte';
import { isValidCameraAr } from '../config';

describe('scrcpy store', () => {
    beforeEach(() => {
        scrcpy.config = { ...DEFAULT_CONFIG };
        scrcpy.logs = [];
        scrcpy.devices = [];
        scrcpy.activeDevice = '';
        scrcpy.historyDevices = [];
        scrcpy.runningDevices = [];
    });

    it('merges config patches', () => {
        scrcpy.updateConfig({ bitrate: 12, sessionMode: 'camera' });

        expect(scrcpy.config.bitrate).toBe(12);
        expect(scrcpy.config.sessionMode).toBe('camera');
    });

    it('keeps the selected device in the config', () => {
        scrcpy.setActiveDevice('device1');

        expect(scrcpy.activeDevice).toBe('device1');
        expect(scrcpy.config.device).toBe('device1');
    });

    it('derives sessionRunning from the active device', () => {
        scrcpy.setActiveDevice('device1');
        scrcpy.runningDevices = ['device1', 'device2'];

        expect(scrcpy.sessionRunning).toBe(true);

        scrcpy.runningDevices = ['device2'];
        expect(scrcpy.sessionRunning).toBe(false);
    });

    it('caps the log ring at 100 entries', () => {
        for (let i = 0; i < 105; i++) scrcpy.addLogs(`line ${i}`);

        expect(scrcpy.logs).toHaveLength(100);
        expect(scrcpy.logs[99].text).toBe('line 104');
    });

    it('deduplicates and caps recent devices', () => {
        for (let i = 0; i < 12; i++) scrcpy.addToHistory(`192.168.0.${i}:5555`);
        scrcpy.addToHistory('192.168.0.5:5555');

        expect(scrcpy.historyDevices).toHaveLength(10);
        expect(scrcpy.historyDevices[0]).toBe('192.168.0.5:5555');
        expect(new Set(scrcpy.historyDevices).size).toBe(10);
    });

    it('normalizes stale persisted enum values', () => {
        const config = normalizeConfig({
            sessionMode: 'invalid',
            audioCodec: 'mp3',
            mirrorAudioSource: 'speaker',
            micSource: 'voice-communication',
            micCodec: 'flac',
            rotation: '45',
            cameraFacing: 'sideways'
        } as any);

        expect(config.sessionMode).toBe('mirror');
        expect(config.audioCodec).toBe('auto');
        expect(config.mirrorAudioSource).toBe('output');
        expect(config.micSource).toBe('mic-voice-communication');
        expect(config.micCodec).toBe('opus');
        expect(config.rotation).toBe('0');
        expect(config.cameraFacing).toBeUndefined();
    });

    it('drops persisted values that do not match their declared type', () => {
        const config = normalizeConfig({
            device: 42,
            turnOff: 'false',
            recordPath: null,
            bitrate: '12',
            fps: Number.NaN,
            vdWidth: Infinity,
            windowX: '100',
            requireAudio: 'yes',
            cameraMicSink: 'yes',
            audioDup: 'yes',
            micSetDefaultSource: 'yes'
        } as any);

        expect(config.device).toBe(DEFAULT_CONFIG.device);
        expect(config.turnOff).toBe(DEFAULT_CONFIG.turnOff);
        expect(config.recordPath).toBe(DEFAULT_CONFIG.recordPath);
        expect(config.bitrate).toBe(DEFAULT_CONFIG.bitrate);
        expect(config.fps).toBe(DEFAULT_CONFIG.fps);
        expect(config.vdWidth).toBe(DEFAULT_CONFIG.vdWidth);
        expect(config.windowX).toBeUndefined();
        expect(config.requireAudio).toBe(false);
        expect(config.cameraMicSink).toBe(false);
        expect(config.audioDup).toBe(false);
        expect(config.micSetDefaultSource).toBe(false);
        expect(normalizeConfig({ requireAudio: true } as any).requireAudio).toBe(true);
        expect(normalizeConfig({ cameraMicSink: true } as any).cameraMicSink).toBe(true);
        expect(normalizeConfig({ micSetDefaultSource: true } as any).micSetDefaultSource).toBe(true);
    });

    it('keeps audio duplication only for the playback source', () => {
        const playback = normalizeConfig({
            mirrorAudioSource: 'playback',
            audioDup: true
        } as any);
        expect(playback.mirrorAudioSource).toBe('playback');
        expect(playback.audioDup).toBe(true);

        const mic = normalizeConfig({
            mirrorAudioSource: 'mic',
            audioDup: true
        } as any);
        expect(mic.audioDup).toBe(false);

        const performance = normalizeConfig({
            mirrorAudioSource: 'voice-performance'
        } as any);
        expect(performance.mirrorAudioSource).toBe('voice-performance');
    });

    it('tracks per-device audio status and clears it when the session stops', () => {
        scrcpy.setActiveDevice('device1');
        scrcpy.sessionStore.setAudioStatus('device1', 'warning');

        expect(scrcpy.audioStatus['device1']).toBe('warning');

        scrcpy.sessionStore.setAudioStatus('device1', 'off');
        expect(scrcpy.audioStatus['device1']).toBeUndefined();
    });

    it('ignores non-object persisted configs', () => {
        expect(normalizeConfig(42 as any)).toEqual(DEFAULT_CONFIG);
        expect(normalizeConfig([1, 2] as any)).toEqual(DEFAULT_CONFIG);
    });

    it('normalizes the new scrcpy 5.1 desktop fields', () => {
        const named = normalizeConfig({
            vdName: '  Área de Trabalho  ',
            res: '1920',
            cameraFacing: '',
            cameraAr: '16:9',
            renderDriver: 'opengl',
            vdWidth: 1920,
            vdHeight: 1080,
            vdDpi: 420,
            cameraZoom: 2,
            micBitrate: 128
        } as any);
        expect(named.vdName).toBe('Área de Trabalho');
        expect(named.res).toBe('1920');
        expect(named.cameraFacing).toBeUndefined();
        expect(named.cameraAr).toBe('16:9');
        expect(named.renderDriver).toBe('opengl');

        const sanitized = normalizeConfig({
            vdName: 'a\nb' + 'x'.repeat(80),
            res: '--bad',
            cameraAr: '16:9 --bad',
            renderDriver: 'evil',
            vdWidth: 0,
            vdHeight: 99999,
            vdDpi: 10,
            cameraZoom: 99,
            micBitrate: 8
        } as any);
        expect(sanitized.vdName).toHaveLength(64);
        expect(sanitized.vdName).not.toContain('\n');
        expect(sanitized.res).toBe('0');
        expect(sanitized.cameraAr).toBeUndefined();
        expect(sanitized.renderDriver).toBeUndefined();
        expect(sanitized.vdWidth).toBe(DEFAULT_CONFIG.vdWidth);
        expect(sanitized.vdHeight).toBe(DEFAULT_CONFIG.vdHeight);
        expect(sanitized.vdDpi).toBe(DEFAULT_CONFIG.vdDpi);
        expect(sanitized.cameraZoom).toBe(1.0);
        expect(sanitized.micBitrate).toBeUndefined();

        const emptyEnums = normalizeConfig({
            rotation: '',
            micCodec: '',
            codec: 'vp9'
        } as any);
        expect(emptyEnums.rotation).toBe('0');
        expect(emptyEnums.micCodec).toBe('opus');
        expect(emptyEnums.codec).toBeUndefined();
    });

    it('validates camera aspect ratios like the Rust backend', () => {
        expect(isValidCameraAr('0')).toBe(true);
        expect(isValidCameraAr('sensor')).toBe(true);
        expect(isValidCameraAr('16:9')).toBe(true);
        expect(isValidCameraAr('1.777')).toBe(true);
        expect(isValidCameraAr('0.0')).toBe(false);
        expect(isValidCameraAr('0:0')).toBe(false);
        expect(isValidCameraAr('1:0')).toBe(false);
        expect(isValidCameraAr('12345678.90123456')).toBe(false);
        expect(isValidCameraAr('16:9:1')).toBe(false);
        expect(isValidCameraAr('')).toBe(false);
        expect(isValidCameraAr('-1:1')).toBe(false);

        expect(normalizeConfig({ cameraAr: ' sensor ' } as any).cameraAr).toBe('sensor');
        expect(normalizeConfig({ cameraAr: '0.0' } as any).cameraAr).toBeUndefined();
        expect(normalizeConfig({ cameraAr: '16:9:1' } as any).cameraAr).toBeUndefined();
    });

    it('normalizes background colors, camera ids, drivers and virtual display names', () => {
        expect(normalizeConfig({ backgroundColor: ' #aBc ' } as any).backgroundColor).toBe(
            '#aBc'
        );
        expect(normalizeConfig({ backgroundColor: '#12345' } as any).backgroundColor).toBe('');
        expect(normalizeConfig({ backgroundColor: 'red' } as any).backgroundColor).toBe('');

        expect(normalizeConfig({ cameraId: ' 0-1:2_a.b ' } as any).cameraId).toBe('0-1:2_a.b');
        expect(normalizeConfig({ cameraId: 'bad id' } as any).cameraId).toBeUndefined();

        expect(normalizeConfig({ renderDriver: ' metal ' } as any).renderDriver).toBe('metal');
        expect(normalizeConfig({ renderDriver: 'auto' } as any).renderDriver).toBeUndefined();
        expect(normalizeConfig({ renderDriver: '' } as any).renderDriver).toBeUndefined();

        const cleaned = normalizeConfig({
            vdName: ' \u0007Display\u007f\u0085\u009f '
        } as any);
        expect(cleaned.vdName).toBe('Display');

        const emoji = normalizeConfig({ vdName: '😀'.repeat(70) } as any).vdName ?? '';
        expect(Array.from(emoji)).toHaveLength(64);
    });

    it('clears obsolete pure HID only when neither HID input is enabled', () => {
        expect(normalizeConfig({ otgPure: true } as any).otgPure).toBe(false);
        expect(normalizeConfig({ otgPure: false, hidKeyboard: false } as any).otgPure).toBe(
            false
        );
        expect(
            normalizeConfig({ otgPure: true, hidKeyboard: true } as any).otgPure
        ).toBe(true);
        expect(normalizeConfig({ otgPure: true, hidMouse: true } as any).otgPure).toBe(true);
    });

    it('caches detected cameras per device and clears only the targeted device', () => {
        scrcpy.sessionStore.detectedCamerasByDevice = {};
        scrcpy.devices = ['devA', 'devB'];
        scrcpy.activeDevice = 'devA';

        scrcpy.detectedCameras = [{ id: '0', name: '0: back' }];
        expect(scrcpy.detectedCameras).toEqual([{ id: '0', name: '0: back' }]);

        scrcpy.activeDevice = 'devB';
        expect(scrcpy.detectedCameras).toEqual([]);

        scrcpy.detectedCameras = [{ id: '1', name: '1: front' }];
        scrcpy.activeDevice = 'devA';
        expect(scrcpy.detectedCameras).toEqual([{ id: '0', name: '0: back' }]);

        scrcpy.detectedCameras = [];
        expect(scrcpy.sessionStore.detectedCamerasByDevice.devA).toBeUndefined();
        expect(scrcpy.sessionStore.detectedCamerasByDevice.devB).toEqual([
            { id: '1', name: '1: front' }
        ]);
    });
});
