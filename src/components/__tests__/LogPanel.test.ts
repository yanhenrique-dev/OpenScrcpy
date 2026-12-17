import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import LogPanel from '../LogPanel.svelte';
import { scrcpy } from '../../lib/scrcpy.svelte';
import { setLocale } from '../../i18n';

const mockInvoke = vi.hoisted(() => vi.fn((..._args: unknown[]) => Promise.resolve()));

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

describe('LogPanel', () => {
    beforeEach(async () => {
        await setLocale('en');
        scrcpy.logs = [];
        mockInvoke.mockClear();
        localStorage.clear();
    });

    it('exposes the console as a live log region', () => {
        render(LogPanel);

        expect(screen.getByRole('log')).toHaveAttribute('aria-live', 'polite');
        expect(screen.getByRole('log')).toHaveAccessibleName('System Console');
    });

    it('toggles the expanded console state', async () => {
        render(LogPanel);

        const expand = screen.getByRole('button', { name: 'Expand console' });
        expect(expand).toHaveAttribute('aria-expanded', 'false');

        await fireEvent.click(expand);

        expect(screen.getByRole('button', { name: 'Collapse console' })).toHaveAttribute(
            'aria-expanded',
            'true'
        );
    });

    it('redacts identifiers and paths in the exported report', async () => {
        localStorage.setItem(
            'scrcpy_config',
            JSON.stringify({ device: 'emulator-5554', recordPath: '/home/alice/Videos' })
        );
        scrcpy.logs = [
            {
                id: 424242,
                time: '10:00:00',
                text: 'connect 192.168.0.5:5555 adb-R5CT1234ABCD /home/alice/Videos',
                level: 'system'
            }
        ];
        render(LogPanel);

        await fireEvent.click(screen.getByRole('button', { name: 'Report' }));

        await waitFor(() =>
            expect(mockInvoke).toHaveBeenCalledWith('save_report', expect.any(Object))
        );
        const payload = mockInvoke.mock.calls[0][1] as { content: string; name: string };
        expect(payload.name).toMatch(/^openscrcpy-logs-\d+\.json$/);

        const report = JSON.parse(payload.content);
        expect(report.logs[0].text).not.toContain('192.168.0.5');
        expect(report.logs[0].text).not.toContain('adb-R5CT1234ABCD');
        expect(report.logs[0].text).not.toContain('/home/alice/Videos');
        expect(report.logs[0].text).toContain('<redacted-ip>');

        const config = JSON.parse(report.localStorage.scrcpy_config);
        expect(config.device).toBe('<redacted>');
        expect(config.recordPath).toBe('<redacted>');
    });
});
