import { afterEach, describe, expect, it, vi } from 'vitest';
import {
    externalLinkHandler,
    isAllowedExternalUrl,
    openExternalUrl
} from '../externalLinks';

const mockInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }));

describe('external links', () => {
    afterEach(() => {
        delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
        vi.restoreAllMocks();
        mockInvoke.mockReset();
    });

    it('only allows HTTPS links on the documented hosts', () => {
        expect(isAllowedExternalUrl('https://github.com/yanhenrique-dev/OpenScrcpy')).toBe(
            true
        );
        expect(isAllowedExternalUrl('https://obsproject.com/')).toBe(true);
        expect(isAllowedExternalUrl('https://liberapay.com/mryofc/donate')).toBe(true);

        expect(isAllowedExternalUrl('http://github.com/yanhenrique-dev/OpenScrcpy')).toBe(
            false
        );
        expect(isAllowedExternalUrl('https://github.com.evil.example/')).toBe(false);
        expect(isAllowedExternalUrl('https://sub.github.com/')).toBe(false);
        expect(isAllowedExternalUrl('javascript:alert(1)')).toBe(false);
        expect(isAllowedExternalUrl('not a url')).toBe(false);
    });

    it('routes allowed links through the backend inside Tauri', async () => {
        (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
        mockInvoke.mockResolvedValue(undefined);

        await openExternalUrl('https://github.com/yanhenrique-dev/OpenScrcpy');
        expect(mockInvoke).toHaveBeenCalledWith('open_external_url', {
            url: 'https://github.com/yanhenrique-dev/OpenScrcpy'
        });

        mockInvoke.mockClear();
        await openExternalUrl('https://evil.example/');
        expect(mockInvoke).not.toHaveBeenCalled();
    });

    it('falls back to a new browser tab outside Tauri', async () => {
        const openSpy = vi.spyOn(window, 'open').mockImplementation(() => null);

        await openExternalUrl('https://obsproject.com/');
        expect(openSpy).toHaveBeenCalledWith(
            'https://obsproject.com/',
            '_blank',
            'noopener,noreferrer'
        );

        openSpy.mockClear();
        await openExternalUrl('http://obsproject.com/');
        expect(openSpy).not.toHaveBeenCalled();
    });

    it('prevents default navigation on anchor clicks', () => {
        const openSpy = vi.spyOn(window, 'open').mockImplementation(() => null);
        const anchor = document.createElement('a');
        anchor.href = 'https://liberapay.com/mryofc/donate';
        document.body.appendChild(anchor);

        const event = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });
        anchor.addEventListener('click', externalLinkHandler);
        anchor.dispatchEvent(event);

        expect(event.defaultPrevented).toBe(true);
        expect(openSpy).toHaveBeenCalledWith(
            'https://liberapay.com/mryofc/donate',
            '_blank',
            'noopener,noreferrer'
        );
        anchor.remove();
    });
});
