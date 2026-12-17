import { beforeEach, describe, expect, it, vi } from 'vitest';
import { DevicesStore } from '../stores/devices.svelte';
import { LogStore } from '../stores/logs.svelte';
import { SettingsStore } from '../stores/settings.svelte';
import { NotificationService } from '../notifications';
import { setLocale, t } from '../../i18n';

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));
vi.mock('@tauri-apps/plugin-notification', () => ({
    isPermissionGranted: vi.fn(() => Promise.resolve(true)),
    requestPermission: vi.fn(() => Promise.resolve('granted')),
    sendNotification: vi.fn()
}));

describe('DevicesStore notification baseline', () => {
    let devices: string[];

    beforeEach(async () => {
        await setLocale('en');
        localStorage.clear();
        devices = ['phone1'];
        mockInvoke.mockReset().mockImplementation((command: string) => {
            if (command === 'get_devices') {
                return Promise.resolve({ devices });
            }
            if (command === 'get_mdns_devices') {
                return Promise.resolve({ services: [] });
            }
            if (command === 'adb_shell') {
                return Promise.resolve({ success: false });
            }
            return Promise.resolve(null);
        });
    });

    it('does not notify for devices present on the first refresh', async () => {
        const settings = new SettingsStore();
        const notifications = new NotificationService(settings);
        const added = vi.spyOn(notifications, 'deviceAdded');
        const store = new DevicesStore(settings, new LogStore(), notifications);

        await store.fetchDevicesOnce();
        expect(added).not.toHaveBeenCalled();

        devices = ['phone1', 'phone2'];
        await store.fetchDevicesOnce();
        expect(added).toHaveBeenCalledWith('phone2');
    });

    it('notifies when a device disappears after the baseline', async () => {
        const settings = new SettingsStore();
        const notifications = new NotificationService(settings);
        const removed = vi.spyOn(notifications, 'deviceRemoved');
        const store = new DevicesStore(settings, new LogStore(), notifications);

        await store.fetchDevicesOnce();
        devices = [];
        await store.fetchDevicesOnce();

        expect(removed).toHaveBeenCalledWith('phone1');
    });

    it('coalesces concurrent refreshes for the same key', async () => {
        let resolveDevices!: (value: unknown) => void;
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_devices') {
                return new Promise(resolve => {
                    resolveDevices = resolve;
                });
            }
            if (command === 'get_mdns_devices') return Promise.resolve({ services: [] });
            if (command === 'adb_shell') return Promise.resolve({ success: false });
            return Promise.resolve(null);
        });
        const settings = new SettingsStore();
        const store = new DevicesStore(
            settings,
            new LogStore(),
            new NotificationService(settings)
        );

        const first = store.fetchDevicesOnce();
        const second = store.fetchDevicesOnce();
        expect(
            mockInvoke.mock.calls.filter(([command]) => command === 'get_devices')
        ).toHaveLength(1);

        resolveDevices({ devices: ['phone1'] });
        await Promise.all([first, second]);
        expect(store.devices).toEqual(['phone1']);
    });

    it('keeps the store busy while refresh leases are held', async () => {
        const settings = new SettingsStore();
        const store = new DevicesStore(
            settings,
            new LogStore(),
            new NotificationService(settings)
        );

        const first = store.acquireRefreshLease();
        const second = store.acquireRefreshLease();
        expect(store.isRefreshing).toBe(true);

        await store.refreshDevices();
        expect(
            mockInvoke.mock.calls.filter(([command]) => command === 'get_devices')
        ).toHaveLength(0);

        first();
        first();
        expect(store.isRefreshing).toBe(true);
        second();
        expect(store.isRefreshing).toBe(false);

        await store.refreshDevices();
        expect(
            mockInvoke.mock.calls.filter(([command]) => command === 'get_devices')
        ).toHaveLength(1);
    });

    it('clears device lists when discovery returns an error', async () => {
        const settings = new SettingsStore();
        const store = new DevicesStore(
            settings,
            new LogStore(),
            new NotificationService(settings)
        );
        await store.fetchDevicesOnce();
        expect(store.devices).toEqual(['phone1']);

        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_devices') {
                return Promise.resolve({ error: true, message: 'adb died' });
            }
            if (command === 'get_mdns_devices') {
                return Promise.resolve({ services: [] });
            }
            return Promise.resolve(null);
        });
        await store.fetchDevicesOnce();

        expect(store.devices).toEqual([]);
        expect(store.unavailableDevices).toEqual([]);
        expect(store.mdnsDevices).toEqual([]);
    });

    it('ignores late responses and new calls after dispose', async () => {
        let resolveDevices!: (value: unknown) => void;
        let devicesCalls = 0;
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_devices') {
                devicesCalls++;
                return new Promise(resolve => {
                    resolveDevices = resolve;
                });
            }
            return Promise.resolve({ services: [] });
        });
        const settings = new SettingsStore();
        const store = new DevicesStore(
            settings,
            new LogStore(),
            new NotificationService(settings)
        );

        const pending = store.fetchDevicesOnce();
        store.dispose();
        resolveDevices({ devices: ['late'] });
        await pending;

        expect(store.devices).toEqual([]);
        await store.fetchDevicesOnce();
        expect(devicesCalls).toBe(1);
    });

    it('backs off failed friendly-name lookups and prunes the cache', async () => {
        let shellCalls = 0;
        mockInvoke.mockImplementation((command: string) => {
            if (command === 'get_devices') return Promise.resolve({ devices });
            if (command === 'get_mdns_devices') return Promise.resolve({ services: [] });
            if (command === 'adb_shell') {
                shellCalls++;
                return Promise.resolve({ success: false });
            }
            return Promise.resolve(null);
        });
        const settings = new SettingsStore();
        const store = new DevicesStore(
            settings,
            new LogStore(),
            new NotificationService(settings)
        );

        const internal = store as unknown as {
            friendlyNameAttempts: Record<string, number>;
        };
        await store.fetchDevicesOnce();
        await vi.waitFor(() => {
            expect(shellCalls).toBe(1);
            expect(internal.friendlyNameAttempts.phone1).toBe(1);
        });

        // The retry is scheduled in the future, so polling does not hammer adb.
        await store.fetchDevicesOnce();
        await new Promise(resolve => setTimeout(resolve, 0));
        expect(shellCalls).toBe(1);

        devices = [];
        await store.fetchDevicesOnce();
        expect(internal.friendlyNameAttempts.phone1).toBeUndefined();
        expect(shellCalls).toBe(1);
    });

    it('uses a silent refresh for the polling facade', async () => {
        const settings = new SettingsStore();
        const logs = new LogStore();
        const store = new DevicesStore(settings, logs, new NotificationService(settings));

        await store.poll();
        await store.poll();

        expect(
            logs.logs.some(entry =>
                entry.text.includes(t('logs.discoveryActive', { count: 1 }))
            )
        ).toBe(false);
    });
});
