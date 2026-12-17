import { invoke } from '@tauri-apps/api/core';
import { t } from '../../i18n';
import type {
    CommandResult,
    DeviceListResult,
    MdnsDevice,
    MdnsDevicesResult,
    UnavailableDevice
} from '../types';
import type { LogStore } from './logs.svelte';
import type { NotificationService } from '../notifications';
import type { SettingsStore } from './settings.svelte';

type ReconnectBackoff = Record<string, { attempts: number; nextAt: number }>;

/** Device discovery, mDNS cache and reconnection bookkeeping. */
export class DevicesStore {
    devices = $state<string[]>([]);
    deviceModels = $state<Record<string, string>>({});
    deviceFriendlyNames = $state<Record<string, string>>({});
    unavailableDevices = $state<UnavailableDevice[]>([]);
    mdnsDevices = $state<MdnsDevice[]>([]);
    activeDevice = $state('');
    isRefreshing = $state(false);
    wirelessSwitching = $state<string | null>(null);

    private active = true;
    private prevDevices: string[] = [];
    /** The first listing seeds the diff; it must not notify for every device
     *  that was already connected when the app started. */
    private hasBaseline = false;
    private mdnsCache: MdnsDevice[] = [];
    private fetchedFriendlyNames = new Set<string>();
    private friendlyNameInFlight = new Set<string>();
    private friendlyNameAttempts: Record<string, number> = {};
    private friendlyNameNextAt: Record<string, number> = {};
    private reconnectInFlight = new Set<string>();
    private reconnectBackoff: ReconnectBackoff = {};
    private fetchInFlight = new Map<string, Promise<void>>();
    /** Bumped for every fetch; a slower response from an older request must
     *  not overwrite the state of a newer one or mutate after dispose(). */
    private requestGeneration = 0;
    /** Bumped by dispose(); long-running loops capture it so a remount cannot
     *  resurrect a loop from the previous lifecycle. */
    private lifecycleGeneration = 0;
    private refreshLeases = new Set<symbol>();

    constructor(
        private readonly settings: SettingsStore,
        private readonly logs: LogStore,
        private readonly notifications: NotificationService
    ) {}

    activate() {
        this.active = true;
    }

    dispose() {
        this.active = false;
        this.requestGeneration++;
        this.lifecycleGeneration++;
        this.isRefreshing = false;
        this.fetchInFlight.clear();
        this.refreshLeases.clear();
    }

    /** Marks the store busy while a multi-step operation owns discovery.
     *  Returns an idempotent release callback so two callers cannot clear
     *  each other's busy state. */
    acquireRefreshLease = (): (() => void) => {
        if (!this.active) return () => {};
        const lease = Symbol('refresh');
        this.refreshLeases.add(lease);
        this.isRefreshing = true;
        return () => {
            if (!this.refreshLeases.delete(lease)) return;
            if (this.refreshLeases.size === 0) this.isRefreshing = false;
        };
    };

    get isActive(): boolean {
        return this.active;
    }

    setActiveDevice(device: string) {
        this.activeDevice = device;
        this.settings.setDevice(device);
    }

    private fetchDevicesOnceUnlocked = async (customPath?: string, silent = false) => {
        const generation = ++this.requestGeneration;
        const isCurrent = () => this.active && generation === this.requestGeneration;
        try {
            const res = await invoke<DeviceListResult>('get_devices', {
                customPath: customPath || this.settings.config.scrcpyPath
            });
            if (!isCurrent()) return;

            if (!res.error) {
                const newDevices = res.devices ?? [];
                if (res.deviceModels) this.deviceModels = res.deviceModels;

                const added = newDevices.filter(d => !this.prevDevices.includes(d));
                const removed = this.prevDevices.filter(d => !newDevices.includes(d));

                added.forEach(device =>
                    this.logs.add(t('logs.newDeviceDiscovered', { device }), 'ok')
                );
                removed.forEach(device =>
                    this.logs.add(t('logs.deviceDisconnected', { device }), 'warn')
                );
                if (this.hasBaseline) {
                    added.forEach(device =>
                        this.notifications.deviceAdded(this.friendlyName(device))
                    );
                    removed.forEach(device =>
                        this.notifications.deviceRemoved(this.friendlyName(device))
                    );
                } else {
                    this.hasBaseline = true;
                }

                this.devices = newDevices;
                this.unavailableDevices = res.unavailable ?? [];
                this.prevDevices = newDevices;
                newDevices.forEach(device => delete this.reconnectBackoff[device]);
                void this.ensureFriendlyNames(newDevices);

                if (!silent && added.length === 0 && removed.length === 0) {
                    this.logs.add(
                        t('logs.discoveryActive', { count: newDevices.length }),
                        'system'
                    );
                }

                if (!newDevices.includes(this.activeDevice)) {
                    this.setActiveDevice(newDevices[0] ?? '');
                }
            } else {
                // A failed listing must not leave the previous device list
                // visible as if those devices were still connected.
                this.devices = [];
                this.unavailableDevices = [];
                this.mdnsDevices = [];
                this.mdnsCache = [];
                if (!silent) {
                    this.logs.add(
                        t('logs.discoveryError', { error: res.message ?? 'unknown error' }),
                        'err'
                    );
                }
            }

            try {
                const mdnsRes = await invoke<MdnsDevicesResult>('get_mdns_devices', {
                    customPath: customPath || this.settings.config.scrcpyPath
                });
                if (!isCurrent()) return;
                if (mdnsRes && !mdnsRes.error && mdnsRes.services) {
                    const parsed = mdnsRes.services.filter(
                        s =>
                            s.service &&
                            (s.service.includes('_adb-tls-connect') ||
                                s.service.includes('_adb-tls-pairing'))
                    );
                    this.mdnsDevices = parsed;
                    this.mdnsCache = parsed;
                } else if (mdnsRes && mdnsRes.error) {
                    console.warn('[ADB MDNS] Failed to get mdns devices:', mdnsRes.message);
                    this.mdnsDevices = [];
                    this.mdnsCache = [];
                }
            } catch (e) {
                if (!isCurrent()) return;
                console.error('Failed to query mDNS devices:', e);
            }
        } catch (e) {
            if (!isCurrent()) return;
            console.error(e);
            this.devices = [];
            this.unavailableDevices = [];
            this.mdnsDevices = [];
            this.mdnsCache = [];
            this.logs.add(t('logs.errorRefreshingDevices', { error: String(e) }), 'err');
        }
    };

    private friendlyName(device: string): string {
        return this.deviceFriendlyNames[device] ?? device;
    }

    private pruneFriendlyNameCaches(serials: string[]) {
        const current = new Set(serials);
        const next: Record<string, string> = {};
        let changed = false;
        for (const [serial, name] of Object.entries(this.deviceFriendlyNames)) {
            if (current.has(serial)) next[serial] = name;
            else changed = true;
        }
        if (changed) this.deviceFriendlyNames = next;
        for (const serial of [...this.fetchedFriendlyNames]) {
            if (!current.has(serial)) this.fetchedFriendlyNames.delete(serial);
        }
        for (const serial of Object.keys(this.friendlyNameAttempts)) {
            if (!current.has(serial)) delete this.friendlyNameAttempts[serial];
        }
        for (const serial of Object.keys(this.friendlyNameNextAt)) {
            if (!current.has(serial)) delete this.friendlyNameNextAt[serial];
        }
    }

    private scheduleFriendlyNameRetry(serial: string, baseDelayMs: number) {
        const attempts = (this.friendlyNameAttempts[serial] ?? 0) + 1;
        this.friendlyNameAttempts[serial] = attempts;
        const delay = Math.min(baseDelayMs * 2 ** (attempts - 1), 5 * 60_000);
        this.friendlyNameNextAt[serial] = Date.now() + delay;
    }

    private ensureFriendlyNames = async (serials: string[]) => {
        if (!this.active) return;
        this.pruneFriendlyNameCaches(serials);
        for (const serial of serials) {
            if (!this.active) return;
            if (this.fetchedFriendlyNames.has(serial)) continue;
            if (this.friendlyNameInFlight.has(serial)) continue;
            if ((this.friendlyNameNextAt[serial] ?? 0) > Date.now()) continue;

            this.friendlyNameInFlight.add(serial);
            const isEmulator = /^emulator-\d+$/.test(serial);
            try {
                const command = isEmulator
                    ? 'getprop ro.boot.qemu.avd_name; getprop ro.kernel.qemu.avd_name'
                    : 'getprop ro.product.marketname; getprop ro.product.manufacturer; getprop ro.product.model';
                const res = await invoke<CommandResult>('adb_shell', {
                    device: serial,
                    command,
                    customPath: this.settings.config.scrcpyPath
                });
                if (!this.active) return;

                if (!res?.success) {
                    // Transient failure (device still authorizing): back off
                    // exponentially instead of hammering adb on every poll.
                    this.scheduleFriendlyNameRetry(serial, 15_000);
                    continue;
                }
                if (isEmulator) {
                    const avdName = (res.output ?? '')
                        .split('\n')
                        .map(line => line.trim())
                        .find(line => line.length > 0);
                    this.deviceFriendlyNames = {
                        ...this.deviceFriendlyNames,
                        [serial]: avdName ? `${avdName.replace(/_/g, ' ')} (${serial})` : serial
                    };
                    this.fetchedFriendlyNames.add(serial);
                    delete this.friendlyNameAttempts[serial];
                    delete this.friendlyNameNextAt[serial];
                    continue;
                }

                const [marketname, manufacturer, model] = (res.output ?? '')
                    .split('\n')
                    .map(line => line.trim());
                const name =
                    marketname ||
                    (manufacturer &&
                    model &&
                    !model.toLowerCase().startsWith(manufacturer.toLowerCase())
                        ? `${manufacturer} ${model}`
                        : model);
                if (name) {
                    this.deviceFriendlyNames = { ...this.deviceFriendlyNames, [serial]: name };
                    this.fetchedFriendlyNames.add(serial);
                    delete this.friendlyNameAttempts[serial];
                    delete this.friendlyNameNextAt[serial];
                } else {
                    // Empty response can happen before boot completes; retry
                    // later with a TTL instead of caching it forever.
                    this.scheduleFriendlyNameRetry(serial, 60_000);
                }
            } catch (e) {
                if (!this.active) return;
                this.scheduleFriendlyNameRetry(serial, 15_000);
                console.error('Failed to fetch friendly name for', serial, e);
            } finally {
                this.friendlyNameInFlight.delete(serial);
            }
        }
    };

    fetchDevicesOnce = (customPath?: string, silent = false): Promise<void> => {
        if (!this.active) return Promise.resolve();
        const pathKey = customPath ?? this.settings.config.scrcpyPath ?? '';
        const key = `${pathKey}\u0000${silent ? '1' : '0'}`;
        const existing = this.fetchInFlight.get(key);
        if (existing) return existing;
        let tracked: Promise<void>;
        tracked = this.fetchDevicesOnceUnlocked(customPath, silent).finally(() => {
            if (this.fetchInFlight.get(key) === tracked) this.fetchInFlight.delete(key);
        });
        this.fetchInFlight.set(key, tracked);
        return tracked;
    };

    /** Silent periodic refresh used by the facade's polling timer. */
    poll = (): Promise<void> => this.fetchDevicesOnce(undefined, true);

    refreshDevices = async (customPath?: string, silent = false) => {
        if (!this.active || this.refreshLeases.size > 0) return;
        const release = this.acquireRefreshLease();
        try {
            await this.fetchDevicesOnce(customPath, silent);
        } finally {
            release();
        }
    };

    refreshDevicesUntilSettled = async (customPath?: string, attempts = 8, delayMs = 2000) => {
        if (!this.active || this.refreshLeases.size > 0) return;
        const lifecycle = this.lifecycleGeneration;
        const release = this.acquireRefreshLease();
        try {
            let prevSnapshot = '';
            for (let i = 0; i <= attempts; i++) {
                if (!this.active || lifecycle !== this.lifecycleGeneration) return;
                await this.fetchDevicesOnce(customPath, true);
                if (!this.active || lifecycle !== this.lifecycleGeneration) return;
                const snapshot = JSON.stringify([this.prevDevices, this.mdnsCache]);
                if (snapshot === prevSnapshot) return;
                prevSnapshot = snapshot;
                if (i < attempts) await new Promise(r => setTimeout(r, delayMs));
            }
        } finally {
            release();
        }
    };

    tryReconnectHistory = () => {
        if (!this.active) return;
        const now = Date.now();
        this.settings.historyDevices.forEach(ip => {
            if (this.prevDevices.includes(ip)) return;
            if (this.reconnectInFlight.has(ip)) return;
            const backoff = this.reconnectBackoff[ip];
            if (backoff && now < backoff.nextAt) return;

            this.reconnectInFlight.add(ip);
            invoke<CommandResult>('adb_connect', {
                ip,
                customPath: this.settings.config.scrcpyPath,
                silent: true
            })
                .then(res => {
                    if (!this.active) return;
                    if (res?.success) delete this.reconnectBackoff[ip];
                    else this.scheduleReconnect(ip);
                })
                .catch(() => {
                    if (this.active) this.scheduleReconnect(ip);
                })
                .finally(() => this.reconnectInFlight.delete(ip));
        });
    };

    private scheduleReconnect = (ip: string) => {
        if (!this.active) return;
        const attempts = (this.reconnectBackoff[ip]?.attempts ?? 0) + 1;
        const delay = Math.min(25000 * 2 ** (attempts - 1), 5 * 60_000);
        this.reconnectBackoff[ip] = { attempts, nextAt: Date.now() + delay };
    };
}
