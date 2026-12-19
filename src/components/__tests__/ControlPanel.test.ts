import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import ControlPanel from '../ControlPanel.svelte';
import { DEFAULT_CONFIG } from '../../lib/scrcpy.svelte';
import { setLocale } from '../../i18n';
import type { ScrcpyConfig } from '../../lib/types';

// The camera virtual-microphone control is Linux-only. Pin the platform so
// this component test behaves the same on the Windows/macOS CI runners.
vi.mock('../../lib/tauri', async importOriginal => {
    const actual = await importOriginal<typeof import('../../lib/tauri')>();
    return { ...actual, isLinux: () => true };
});

function props(config: ScrcpyConfig = { ...DEFAULT_CONFIG }) {
    return {
        config,
        setConfig: vi.fn(),
        onStart: vi.fn(),
        onStop: vi.fn(),
        isRunning: false,
        onListOptions: vi.fn()
    };
}

describe('ControlPanel', () => {
    beforeEach(async () => {
        await setLocale('en');
    });

    it('renders the mirror panel by default', () => {
        render(ControlPanel, { props: props() });

        expect(screen.getByText('Input enhancements')).toBeInTheDocument();
        expect(screen.queryByText('Webcam pro tip')).not.toBeInTheDocument();
    });

    it('renders the camera panel for camera sessions', () => {
        render(ControlPanel, {
            props: props({ ...DEFAULT_CONFIG, sessionMode: 'camera' })
        });

        expect(screen.getByText('Webcam pro tip')).toBeInTheDocument();
        expect(screen.queryByText('Input enhancements')).not.toBeInTheDocument();
    });

    it('offers the virtual microphone route in camera mode on Linux', () => {
        render(ControlPanel, {
            props: props({ ...DEFAULT_CONFIG, sessionMode: 'camera' })
        });

        expect(
            screen.getByRole('switch', { name: 'Virtual microphone' })
        ).toBeInTheDocument();
    });

    it('hides the virtual microphone route when camera audio is off', () => {
        render(ControlPanel, {
            props: props({
                ...DEFAULT_CONFIG,
                sessionMode: 'camera',
                audioEnabled: false
            })
        });

        expect(
            screen.queryByRole('switch', { name: 'Virtual microphone' })
        ).not.toBeInTheDocument();
    });

    it('renders the mic panel for mic sessions', () => {
        render(ControlPanel, {
            props: props({ ...DEFAULT_CONFIG, sessionMode: 'mic' })
        });

        expect(screen.getByText('Microphone Bridge')).toBeInTheDocument();
        expect(
            screen.getByRole('switch', { name: 'Set as default microphone' })
        ).toBeInTheDocument();
    });

    it('switches the capture source from the tabs', async () => {
        const p = props();
        render(ControlPanel, { props: p });

        await fireEvent.click(screen.getByRole('tab', { name: 'Camera' }));

        expect(p.setConfig).toHaveBeenCalledWith(
            expect.objectContaining({ sessionMode: 'camera' })
        );
    });

    it('shows the audio health badge only for a running session', () => {
        render(ControlPanel, {
            props: { ...props(), isRunning: true, audioStatus: 'warning' }
        });

        const badge = screen.getByText('Audio unavailable');
        expect(badge).toBeInTheDocument();
        expect(badge).toHaveAttribute('data-audio', 'warning');
    });

    it('hides the audio badge when the session is stopped', () => {
        render(ControlPanel, { props: { ...props(), audioStatus: 'error' } });

        expect(screen.queryByText('Audio failed')).not.toBeInTheDocument();
    });

    it('lets desktop mode name the virtual display', async () => {
        const p = props({ ...DEFAULT_CONFIG, sessionMode: 'desktop' });
        render(ControlPanel, { props: p });

        const input = screen.getByLabelText('Display name');
        expect(input).toHaveAttribute('maxlength', '64');
        await fireEvent.input(input, { target: { value: 'Work' } });
        expect(p.setConfig).toHaveBeenCalledWith(expect.objectContaining({ vdName: 'Work' }));
    });
});
