import { afterEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import BoundaryHarness from '../../test/fixtures/BoundaryHarness.svelte';

const mockInvoke = vi.hoisted(() => vi.fn((..._args: unknown[]) => Promise.resolve()));

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

describe('ErrorBoundary', () => {
    afterEach(() => {
        vi.restoreAllMocks();
        mockInvoke.mockClear();
        localStorage.clear();
    });

    it('renders the recovery UI when a child throws', () => {
        vi.spyOn(console, 'error').mockImplementation(() => {});

        render(BoundaryHarness, { props: { shouldThrow: true } });

        expect(screen.getByText('System Breach Detected')).toBeInTheDocument();
        expect(screen.getByText('boom')).toBeInTheDocument();
        expect(screen.getByRole('button', { name: 'Reboot' })).toBeInTheDocument();
    });

    it('renders children when nothing throws', () => {
        render(BoundaryHarness, { props: { shouldThrow: false } });

        expect(screen.getByText('safe content')).toBeInTheDocument();
        expect(screen.queryByText('System Breach Detected')).not.toBeInTheDocument();
    });

    it('redacts identifiers from exported diagnostics', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => {});
        localStorage.setItem(
            'scrcpy_config',
            JSON.stringify({
                device: '192.168.0.5:5555',
                scrcpyPath: '/home/alice/scrcpy',
                bitrate: 8
            })
        );
        render(BoundaryHarness, {
            props: {
                shouldThrow: true,
                message: 'connect 192.168.0.5:5555 adb-R5CT1234ABCD failed at /home/alice/scrcpy'
            }
        });

        await fireEvent.click(screen.getByRole('button', { name: 'Export logs' }));

        await waitFor(() =>
            expect(mockInvoke).toHaveBeenCalledWith('save_report', expect.any(Object))
        );
        const payload = mockInvoke.mock.calls[0][1] as { content: string; name: string };
        expect(payload.name).toMatch(/^openscrcpy-diagnostics-\d+\.json$/);

        const report = JSON.parse(payload.content);
        expect(report.error).not.toContain('192.168.0.5');
        expect(report.error).not.toContain('adb-R5CT1234ABCD');
        expect(report.error).not.toContain('/home/alice/scrcpy');
        expect(report.error).toContain('<redacted-ip>');
        expect(report.error).toContain('<redacted-device>');
        expect(report.error).toContain('<redacted-path>');

        const config = JSON.parse(report.localStorage.scrcpy_config);
        expect(config.device).toBe('<redacted>');
        expect(config.scrcpyPath).toBe('<redacted>');
        expect(config.bitrate).toBe(8);
    });
});
