import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PhysicalPosition, PhysicalSize } from '@tauri-apps/api/dpi';
import { isOnAnyMonitor, setupMainWindowState } from '../windowState';

const mockWindow = vi.hoisted(() => ({
    isMaximized: vi.fn(() => Promise.resolve(false)),
    outerSize: vi.fn(() => Promise.resolve(new PhysicalSize(1200, 890))),
    outerPosition: vi.fn(() => Promise.resolve(new PhysicalPosition(0, 0))),
    setSize: vi.fn(() => Promise.resolve()),
    setPosition: vi.fn(() => Promise.resolve()),
    maximize: vi.fn(() => Promise.resolve()),
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
    availableMonitors: vi.fn(() => Promise.resolve([
        { position: new PhysicalPosition(0, 0), size: new PhysicalSize(1920, 1080) }
    ]))
}));

vi.mock('@tauri-apps/api/window', () => ({
    getCurrentWindow: () => mockWindow,
    availableMonitors: () => mockWindow.availableMonitors()
}));

describe('main window state', () => {
    beforeEach(() => {
        localStorage.clear();
        (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
        Object.values(mockWindow).forEach(fn => fn.mockClear());
    });

    afterEach(() => {
        delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    });

    it('restores the saved size and position', async () => {
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 1300, height: 900, x: 40, y: 60, maximized: false })
        );

        const cleanup = setupMainWindowState();

        await vi.waitFor(() => expect(mockWindow.setPosition).toHaveBeenCalled());
        expect(mockWindow.setSize).toHaveBeenCalledWith(new PhysicalSize(1300, 900));
        expect(mockWindow.setPosition).toHaveBeenCalledWith(new PhysicalPosition(40, 60));
        expect(mockWindow.maximize).not.toHaveBeenCalled();

        cleanup();
    });

    it('migrates the legacy misspelled key', async () => {
        localStorage.setItem(
            'opensrcpy_window_state',
            JSON.stringify({ width: 1300, height: 900, x: 40, y: 60, maximized: false })
        );

        const cleanup = setupMainWindowState();

        await vi.waitFor(() => expect(mockWindow.setSize).toHaveBeenCalled());
        expect(localStorage.getItem('openscrcpy_window_state')).not.toBeNull();
        expect(localStorage.getItem('opensrcpy_window_state')).toBeNull();

        cleanup();
    });

    it('does not restore a position outside every monitor', async () => {
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 1200, height: 890, x: 5000, y: 60, maximized: false })
        );

        const cleanup = setupMainWindowState();

        await vi.waitFor(() => expect(mockWindow.setSize).toHaveBeenCalled());
        await new Promise(resolve => setTimeout(resolve, 0));
        expect(mockWindow.setPosition).not.toHaveBeenCalled();

        cleanup();
    });

    it('detects whether a rectangle intersects a monitor', () => {
        const monitor = { position: new PhysicalPosition(0, 0), size: new PhysicalSize(1920, 1080) };
        expect(isOnAnyMonitor({ width: 1200, height: 890, x: 40, y: 60, maximized: false }, [monitor])).toBe(true);
        expect(isOnAnyMonitor({ width: 1200, height: 890, x: 3000, y: 60, maximized: false }, [monitor])).toBe(false);
        expect(isOnAnyMonitor({ width: 1200, height: 890, x: 40, y: 60, maximized: false }, [])).toBe(false);
    });

    it('ignores invalid saved geometry', async () => {
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 10, height: 10, x: 0, y: 0, maximized: false })
        );

        const cleanup = setupMainWindowState();
        await new Promise(resolve => setTimeout(resolve, 0));

        expect(mockWindow.setSize).not.toHaveBeenCalled();
        cleanup();
    });

    it('only restores the maximized state for a real boolean true', async () => {
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 1300, height: 900, x: 40, y: 60, maximized: 'false' })
        );

        const cleanup = setupMainWindowState();
        await vi.waitFor(() => expect(mockWindow.setSize).toHaveBeenCalled());
        await new Promise(resolve => setTimeout(resolve, 0));

        expect(mockWindow.maximize).not.toHaveBeenCalled();
        cleanup();

        mockWindow.setSize.mockClear();
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 1300, height: 900, x: 40, y: 60, maximized: true })
        );
        const cleanup2 = setupMainWindowState();
        await vi.waitFor(() => expect(mockWindow.maximize).toHaveBeenCalled());
        cleanup2();
    });

    it('stops restoring when disposed while awaiting the monitor list', async () => {
        let resolveMonitors!: (
            monitors: { position: PhysicalPosition; size: PhysicalSize }[]
        ) => void;
        mockWindow.availableMonitors.mockImplementationOnce(
            () =>
                new Promise(resolve => {
                    resolveMonitors = resolve;
                })
        );
        localStorage.setItem(
            'openscrcpy_window_state',
            JSON.stringify({ width: 1300, height: 900, x: 40, y: 60, maximized: false })
        );

        const cleanup = setupMainWindowState();
        await vi.waitFor(() => expect(mockWindow.setSize).toHaveBeenCalled());
        cleanup();

        resolveMonitors([
            { position: new PhysicalPosition(0, 0), size: new PhysicalSize(1920, 1080) }
        ]);
        await new Promise(resolve => setTimeout(resolve, 0));

        expect(mockWindow.setPosition).not.toHaveBeenCalled();
        expect(mockWindow.onResized).not.toHaveBeenCalled();
    });

    it('drains listeners that resolve after cleanup', async () => {
        let resolveResize!: (unlisten: () => void) => void;
        const unlisten = vi.fn();
        mockWindow.onResized.mockImplementationOnce(
            () =>
                new Promise(resolve => {
                    resolveResize = resolve;
                })
        );

        const cleanup = setupMainWindowState();
        await vi.waitFor(() => expect(resolveResize).toBeDefined());
        cleanup();
        resolveResize(unlisten);
        await new Promise(resolve => setTimeout(resolve, 0));

        expect(unlisten).toHaveBeenCalled();
        expect(mockWindow.onMoved).not.toHaveBeenCalled();
    });
});
