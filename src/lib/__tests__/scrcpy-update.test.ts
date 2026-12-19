import { beforeEach, describe, expect, it, vi } from 'vitest';
import { scrcpy } from '../scrcpy.svelte';
import { alert, closeAlert } from '../alerts.svelte';
import { setLocale, t } from '../../i18n';

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/api/event', () => ({
    listen: vi.fn(() => Promise.resolve(() => {}))
}));
vi.mock('@tauri-apps/api/app', () => ({
    getVersion: vi.fn(() => Promise.resolve('2.0.0'))
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

describe('scrcpy update check', () => {
    beforeEach(async () => {
        await setLocale('en');
        closeAlert();
        mockInvoke.mockReset();
        scrcpy.scrcpyStatus = { found: true, message: 'ok' };
        scrcpy.isDownloading = false;
        scrcpy.config = { ...scrcpy.config, scrcpyPath: undefined };
    });

    it('shows an alert when a newer scrcpy is available', async () => {
        mockInvoke.mockResolvedValue({
            update_available: true,
            local_version: '2.0.0',
            latest_version: '2.1.0'
        });

        await scrcpy.checkScrcpyUpdate();

        expect(alert.isOpen).toBe(true);
        expect(alert.title).toBe(t('alerts.updateAvailableTitle'));
        expect(alert.message).toContain('2.1.0');
    });

    it('runs download-complete side effects once per download', async () => {
        const refresh = vi
            .spyOn(scrcpy.deviceStore, 'refreshDevicesUntilSettled')
            .mockResolvedValue();
        const check = vi.spyOn(scrcpy.engineStore, 'checkScrcpy').mockResolvedValue(true);
        mockInvoke.mockResolvedValue(undefined);

        try {
            await expect(scrcpy.downloadScrcpy()).resolves.toBe(true);
            expect(scrcpy.isDownloading).toBe(false);
            expect(scrcpy.downloadProgress).toBe(100);
            expect(refresh).toHaveBeenCalledTimes(1);
            expect(check).toHaveBeenCalledTimes(1);

            // A duplicate completion event must not refresh twice.
            scrcpy.applySessionStatus({ type: 'download-complete' });
            expect(refresh).toHaveBeenCalledTimes(1);

            scrcpy.applySessionStatus({ type: 'downloading' });
            expect(scrcpy.isDownloading).toBe(true);
            scrcpy.applySessionStatus({ type: 'download-complete' });
            expect(refresh).toHaveBeenCalledTimes(2);
            expect(check).toHaveBeenCalledTimes(2);
            expect(scrcpy.isDownloading).toBe(false);
        } finally {
            refresh.mockRestore();
            check.mockRestore();
        }
    });

    it('localizes missing binary statuses', async () => {
        localStorage.setItem('scrcpy_onboarding_done', 'true');
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'check_scrcpy') {
                return Promise.resolve({
                    found: false,
                    message: 'Failed to start scrcpy: permission denied'
                });
            }
            return Promise.resolve(null);
        });

        await expect(scrcpy.checkScrcpy()).resolves.toBe(false);
        expect(scrcpy.scrcpyStatus).toEqual({
            found: false,
            message: t('header.scrcpyCheckFailed')
        });

        mockInvoke.mockImplementation((command: string) => {
            if (command === 'check_scrcpy') {
                return Promise.resolve({ found: false, message: 'binary not found' });
            }
            return Promise.resolve(null);
        });
        await scrcpy.checkScrcpy();
        expect(scrcpy.scrcpyStatus.message).toBe(t('header.scrcpyNotFound'));
    });
});
