import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { scrcpy, DEFAULT_CONFIG } from '../scrcpy.svelte';
import { alert, closeAlert } from '../alerts.svelte';
import { t } from '../../i18n';

const mockInvoke = vi.hoisted(() => vi.fn());
const mockListeners = vi.hoisted(
    () => new Map<string, (event: { payload: unknown }) => void>()
);

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/api/event', () => ({
    listen: vi.fn((event: string, handler: (event: { payload: unknown }) => void) => {
        mockListeners.set(event, handler);
        return Promise.resolve(() => {});
    })
}));
vi.mock('@tauri-apps/api/app', () => ({
    getVersion: vi.fn(() => Promise.resolve('2.0.0'))
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-notification', () => ({
    isPermissionGranted: vi.fn(() => Promise.resolve(true)),
    requestPermission: vi.fn(() => Promise.resolve('granted')),
    sendNotification: vi.fn()
}));

function resetStore() {
    scrcpy.destroy();
    scrcpy.deviceStore.activate();
    scrcpy.sessionStore.activate();
    scrcpy.engineStore.activate();
    scrcpy.config = { ...DEFAULT_CONFIG };
    scrcpy.logs = [];
    scrcpy.devices = [];
    scrcpy.deviceModels = {};
    scrcpy.deviceFriendlyNames = {};
    scrcpy.unavailableDevices = [];
    scrcpy.mdnsDevices = [];
    scrcpy.activeDevice = '';
    scrcpy.runningDevices = [];
    scrcpy.isRefreshing = false;
    scrcpy.isStarting = false;
    scrcpy.scrcpyStatus = { found: false, message: '' };
    scrcpy.renderDriverSupport = {
        hostOs: 'unknown',
        supportsRenderDriver: false,
        supportedDrivers: []
    };
    scrcpy.isDownloading = false;
    scrcpy.downloadError = null;
    scrcpy.isOnboardingOpen = false;
    scrcpy.backgroundMode = false;
    scrcpy.notificationsEnabled = false;
    scrcpy.notifications.reset();
}

describe('scrcpy store — integration', () => {
    beforeEach(() => {
        localStorage.clear();
        mockInvoke.mockReset();
        mockListeners.clear();
        resetStore();
    });

    afterEach(() => {
        vi.restoreAllMocks();
    });

    it('notifies only for unexpected session endings', () => {
        const ended = vi
            .spyOn(scrcpy.notifications, 'sessionEnded')
            .mockImplementation(() => {});

        scrcpy.applySessionStatus({ device: 'device1', running: false, reason: 'stopped' });
        expect(ended).not.toHaveBeenCalled();

        scrcpy.applySessionStatus({
            device: 'device1',
            running: false,
            reason: 'exited',
            success: true
        });
        expect(ended).not.toHaveBeenCalled();

        scrcpy.applySessionStatus({
            device: 'device1',
            running: false,
            reason: 'exited',
            success: false
        });
        expect(ended).toHaveBeenCalledWith('device1');

        ended.mockClear();
        scrcpy.runningDevices = ['device1'];
        scrcpy.sessionStore.audioStatusByDevice = { device1: 'warning' };
        scrcpy.applySessionStatus({ device: 'device1', running: false, reason: 'error' });
        expect(ended).toHaveBeenCalledWith('device1');
        expect(scrcpy.runningDevices).not.toContain('device1');
        expect(scrcpy.sessionStore.audioStatusByDevice.device1).toBeUndefined();
    });

    it('forwards backend scrcpy-log events into the console log', async () => {
        (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_videos_dir') return Promise.resolve('/videos');
            if (command === 'check_scrcpy') return Promise.resolve({ found: true, message: 'ok' });
            if (command === 'get_render_drivers') {
                return Promise.resolve({
                    hostOs: 'linux',
                    supportsRenderDriver: false,
                    supportedDrivers: []
                });
            }
            return Promise.resolve(null);
        });
        const refresh = vi
            .spyOn(scrcpy.deviceStore, 'refreshDevicesUntilSettled')
            .mockResolvedValue();
        const appUpdate = vi
            .spyOn(scrcpy.engineStore, 'checkForAppUpdate')
            .mockResolvedValue(null);
        const scrcpyUpdate = vi
            .spyOn(scrcpy.engineStore, 'checkScrcpyUpdate')
            .mockResolvedValue(undefined);

        try {
            await scrcpy.init();
            const handler = mockListeners.get('scrcpy-log');
            expect(handler).toBeDefined();

            handler?.({ payload: '[AUDIO] codec failed\n[SYSTEM] retrying' });

            expect(scrcpy.logs.map(entry => entry.text)).toEqual(
                expect.arrayContaining(['[AUDIO] codec failed', '[SYSTEM] retrying'])
            );
        } finally {
            scrcpy.destroy();
            delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
            refresh.mockRestore();
            appUpdate.mockRestore();
            scrcpyUpdate.mockRestore();
        }
    });

    it('guards against a second concurrent start', async () => {
        scrcpy.setActiveDevice('device1');
        let finish!: (value: unknown) => void;
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'run_scrcpy') {
                return new Promise(resolve => {
                    finish = resolve;
                });
            }
            return Promise.resolve(null);
        });

        const first = scrcpy.startSession();
        const second = scrcpy.startSession();

        expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === 'run_scrcpy')).toHaveLength(1);
        expect(scrcpy.isStarting).toBe(true);

        finish(null);
        await Promise.all([first, second]);

        expect(scrcpy.isStarting).toBe(false);
    });

    it('guards against a second concurrent download', async () => {
        let finish!: (value: unknown) => void;
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'download_scrcpy') {
                return new Promise(resolve => {
                    finish = resolve;
                });
            }
            return Promise.resolve(null);
        });

        const first = scrcpy.downloadScrcpy();
        const second = scrcpy.downloadScrcpy();

        expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === 'download_scrcpy')).toHaveLength(1);
        expect(scrcpy.isDownloading).toBe(true);

        finish(null);
        await Promise.all([first, second]);
        expect(scrcpy.isDownloading).toBe(false);
    });

    it('updates binary status and render drivers after a successful check', async () => {
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'check_scrcpy') return Promise.resolve({ found: true, message: 'ok' });
            if (command === 'get_render_drivers') {
                return Promise.resolve({
                    hostOs: 'linux',
                    supportsRenderDriver: true,
                    supportedDrivers: [{ id: 'opengl', label: 'OpenGL' }]
                });
            }
            return Promise.resolve(null);
        });

        await expect(scrcpy.checkScrcpy()).resolves.toBe(true);
        expect(scrcpy.scrcpyStatus).toEqual({ found: true, message: 'ok' });
        expect(scrcpy.renderDriverSupport.supportsRenderDriver).toBe(true);
        expect(scrcpy.renderDriverSupport.supportedDrivers).toEqual([
            { id: 'opengl', label: 'OpenGL' }
        ]);
    });

    it('opens onboarding when the scrcpy bundle is missing', async () => {
        localStorage.removeItem('scrcpy_onboarding_done');
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'check_scrcpy') return Promise.resolve({ found: false, message: 'missing' });
            if (command === 'get_render_drivers') return Promise.resolve(null);
            return Promise.resolve(null);
        });

        await expect(scrcpy.checkScrcpy()).resolves.toBe(false);
        expect(scrcpy.isOnboardingOpen).toBe(true);
    });

    it('loads devices, unavailable transports and mDNS records', async () => {
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_devices') {
                return Promise.resolve({
                    devices: ['usb1'],
                    deviceModels: { usb1: 'Pixel 7' },
                    unavailable: [{ serial: 'usb2', state: 'offline' }]
                });
            }
            if (command === 'get_mdns_devices') {
                return Promise.resolve({
                    services: [
                        {
                            name: 'adb-Phone',
                            service: '_adb-tls-connect._tcp',
                            address: '192.168.0.5:5555'
                        }
                    ]
                });
            }
            return Promise.resolve({ success: false });
        });

        await scrcpy.refreshDevices();

        expect(scrcpy.devices).toEqual(['usb1']);
        expect(scrcpy.deviceModels.usb1).toBe('Pixel 7');
        expect(scrcpy.unavailableDevices).toEqual([{ serial: 'usb2', state: 'offline' }]);
        expect(scrcpy.mdnsDevices).toHaveLength(1);
        expect(scrcpy.mdnsDevices[0].address).toBe('192.168.0.5:5555');
    });

    it('initializes settings, engine status and discovery', async () => {
        localStorage.setItem('scrcpy_config', JSON.stringify({ bitrate: 12 }));
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_videos_dir') return Promise.resolve('/videos');
            if (command === 'check_scrcpy') return Promise.resolve({ found: true, message: 'ok' });
            if (command === 'get_render_drivers') {
                return Promise.resolve({
                    hostOs: 'linux',
                    supportsRenderDriver: false,
                    supportedDrivers: []
                });
            }
            return Promise.resolve(null);
        });
        const refresh = vi
            .spyOn(scrcpy.deviceStore, 'refreshDevicesUntilSettled')
            .mockResolvedValue();

        await scrcpy.init();

        expect(scrcpy.config.bitrate).toBe(12);
        expect(scrcpy.config.recordPath).toBe('/videos');
        expect(scrcpy.scrcpyStatus.found).toBe(true);
        expect(refresh).toHaveBeenCalled();

        scrcpy.destroy();
    });
});

describe('scrcpy store — actions', () => {
    beforeEach(() => {
        localStorage.clear();
        mockInvoke.mockReset();
        mockListeners.clear();
        resetStore();
    });

    afterEach(() => {
        vi.restoreAllMocks();
    });

    it('installs APKs and pushes other files through the right command', async () => {
        scrcpy.setActiveDevice('device1');
        mockInvoke.mockResolvedValue({ success: true, message: 'ok' });

        await scrcpy.handleFileOperation('/tmp/app.apk');
        await scrcpy.handleFileOperation('/tmp/photo.jpg');

        const commands = mockInvoke.mock.calls.map(([command]) => command);
        expect(commands).toContain('install_apk');
        expect(commands).toContain('push_file');
    });

    it('reports a download failure and clears the busy flag', async () => {
        mockInvoke.mockRejectedValue(new Error('network down'));

        await scrcpy.downloadScrcpy();

        expect(scrcpy.isDownloading).toBe(false);
        expect(scrcpy.downloadError).toBeTruthy();
    });

    it('shows an alert when starting a session fails', async () => {
        closeAlert();
        scrcpy.setActiveDevice('device1');
        mockInvoke.mockRejectedValueOnce(new Error('spawn failed'));

        await scrcpy.runScrcpy({ ...DEFAULT_CONFIG, device: 'device1' });

        expect(alert.isOpen).toBe(true);
        expect(alert.title).toBe(t('alerts.startFailedTitle'));
        expect(alert.message).toContain('spawn failed');
        expect(scrcpy.isStarting).toBe(false);
        closeAlert();
    });

    it('persists the onboarding completion flag', () => {
        scrcpy.isOnboardingOpen = true;

        scrcpy.completeOnboarding();

        expect(scrcpy.isOnboardingOpen).toBe(false);
        expect(localStorage.getItem('scrcpy_onboarding_done')).toBe('true');
    });

    it('applies the color mode to the document', () => {
        scrcpy.setColorMode('dark');
        expect(document.documentElement.getAttribute('data-mode')).toBe('dark');

        scrcpy.setColorMode('light');
        expect(document.documentElement.getAttribute('data-mode')).toBe('light');
    });

    it('stops the active device session', async () => {
        mockInvoke.mockResolvedValue(null);

        await scrcpy.stopScrcpy('device1');

        expect(mockInvoke).toHaveBeenCalledWith('stop_scrcpy', { device: 'device1' });
    });

    it('pairs a device and refreshes discovery', async () => {
        const refresh = vi.spyOn(scrcpy, 'refreshDevicesUntilSettled').mockResolvedValue();
        mockInvoke.mockResolvedValue({ success: true, message: 'paired' });

        const result = await scrcpy.pairDevice('192.168.0.5:5555', '123456');

        expect(result.success).toBe(true);
        expect(mockInvoke).toHaveBeenCalledWith('adb_pair', {
            ip: '192.168.0.5:5555',
            code: '123456',
            customPath: undefined
        });
        expect(refresh).toHaveBeenCalled();
    });

    it('switches a USB device to wireless and stores the address', async () => {
        const refresh = vi.spyOn(scrcpy, 'refreshDevices').mockResolvedValue();
        mockInvoke.mockResolvedValue({ success: true, message: 'ok', ip: '192.168.0.9' });

        await scrcpy.handleGotoWireless('usb1');

        expect(scrcpy.wirelessSwitching).toBeNull();
        expect(scrcpy.historyDevices).toContain('192.168.0.9:5555');
        expect(refresh).toHaveBeenCalled();
    });
});
