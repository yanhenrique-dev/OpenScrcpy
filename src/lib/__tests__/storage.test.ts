import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
    loadStoredJSON,
    loadStoredStringArray,
    redactDiagnosticText,
    redactLogs,
    safeGetItem,
    safeRemoveItem,
    safeSetItem,
    sanitizeWindowPositions,
    storageSnapshot
} from '../storage';

describe('safe storage helpers', () => {
    beforeEach(() => localStorage.clear());
    afterEach(() => vi.restoreAllMocks());

    it('reads and writes values', () => {
        safeSetItem('key', 'value');
        expect(safeGetItem('key')).toBe('value');
        safeRemoveItem('key');
        expect(safeGetItem('key')).toBeNull();
    });

    it('falls back when JSON is corrupt', () => {
        safeSetItem('broken', '{not-json');
        expect(loadStoredJSON('broken', { ok: true })).toEqual({ ok: true });
    });

    it('does not throw when storage writes are blocked', () => {
        vi.spyOn(localStorage, 'setItem').mockImplementation(() => {
            throw new DOMException('quota exceeded', 'QuotaExceededError');
        });

        expect(() => safeSetItem('key', 'value')).not.toThrow();
    });

    it('exports only allowlisted keys', () => {
        safeSetItem('scrcpy_config', '{"x":1}');
        safeSetItem('scrcpy_history', '["private"]');
        safeSetItem('other', 'secret');

        expect(storageSnapshot(['scrcpy_config'])).toEqual({
            scrcpy_config: '{"x":1}'
        });
    });

    it('redacts device and personal paths from the diagnostics config', () => {
        safeSetItem(
            'scrcpy_config',
            JSON.stringify({
                device: 'emulator-5554',
                scrcpyPath: '/home/alice/scrcpy',
                recordPath: '/home/alice/Videos',
                bitrate: 8
            })
        );

        const exported = JSON.parse(storageSnapshot(['scrcpy_config']).scrcpy_config);

        expect(exported.device).toBe('<redacted>');
        expect(exported.scrcpyPath).toBe('<redacted>');
        expect(exported.recordPath).toBe('<redacted>');
        expect(exported.bitrate).toBe(8);
    });

    it('redacts the full snapshot too and never exports device history', () => {
        safeSetItem('scrcpy_history', JSON.stringify(['192.168.0.5:5555']));
        safeSetItem(
            'scrcpy_config',
            JSON.stringify({ device: '192.168.0.5:5555', scrcpyPath: '/home/alice/scrcpy' })
        );

        const snapshot = storageSnapshot();
        const config = JSON.parse(snapshot.scrcpy_config);

        expect(snapshot.scrcpy_history).toBeUndefined();
        expect(config.device).toBe('<redacted>');
        expect(config.scrcpyPath).toBe('<redacted>');
    });

    it('rejects malformed stored arrays and window positions', () => {
        safeSetItem('history', JSON.stringify({ not: 'an array' }));
        safeSetItem('positions', JSON.stringify({
            good: { x: 10, y: 20 },
            bad: { x: 'ten', y: 20 },
            nil: null
        }));

        expect(loadStoredStringArray('history', ['fallback'])).toEqual(['fallback']);
        expect(sanitizeWindowPositions(JSON.parse(safeGetItem('positions') ?? '{}'))).toEqual({
            good: { x: 10, y: 20 }
        });
        expect(sanitizeWindowPositions(null)).toEqual({});
        expect(sanitizeWindowPositions([])).toEqual({});
    });

    it('redacts addresses, serials and personal paths from diagnostic text', () => {
        const text =
            'connect 192.168.0.5:5555 via adb-R5CT1234ABCD, emulator-5554, ' +
            '[2001:db8::1]:5555, serial R5CT1234ABCD at /home/alice/Videos ' +
            'and C:\\Users\\alice\\secret.txt';

        const redacted = redactDiagnosticText(text);

        expect(redacted).not.toContain('192.168.0.5');
        expect(redacted).not.toContain('adb-R5CT1234ABCD');
        expect(redacted).not.toContain('emulator-5554');
        expect(redacted).not.toContain('2001:db8::1');
        expect(redacted).not.toContain('R5CT1234ABCD');
        expect(redacted).not.toContain('/home/alice/Videos');
        expect(redacted).not.toContain('C:\\Users\\alice\\secret.txt');
        expect(redacted).toContain('<redacted-ip>');
        expect(redacted).toContain('<redacted-device>');
        expect(redacted).toContain('<redacted-path>');
    });

    it('redacts log copies without mutating the originals', () => {
        const entries = [
            { time: '10:00:00', text: 'Connecting to 192.168.0.5:5555', level: 'system' as const },
            { time: '10:00:01', text: 'ok', level: 'ok' as const }
        ];

        const redacted = redactLogs(entries);

        expect(redacted[0].text).toBe('Connecting to <redacted-ip>');
        expect(redacted[0].time).toBe('10:00:00');
        expect(redacted[0].level).toBe('system');
        expect(entries[0].text).toBe('Connecting to 192.168.0.5:5555');
        expect(redacted[1].text).toBe('ok');
    });
});
