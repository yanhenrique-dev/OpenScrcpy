import { invoke } from '@tauri-apps/api/core';
import { isTauri } from './tauri';

/** Hosts accepted by the Rust `open_external_url` command. */
const ALLOWED_HOSTS = ['github.com', 'obsproject.com', 'liberapay.com'];

export function isAllowedExternalUrl(url: string): boolean {
    try {
        const parsed = new URL(url);
        if (parsed.protocol !== 'https:') return false;
        return ALLOWED_HOSTS.some(host => parsed.hostname.toLowerCase() === host);
    } catch {
        return false;
    }
}

/**
 * Opens an external link in the system browser. Inside Tauri an anchor with
 * `target="_blank"` does not navigate, so the click is routed through the
 * allowlisted Rust command; in browser preview it falls back to a new tab.
 */
export async function openExternalUrl(url: string): Promise<void> {
    if (!isAllowedExternalUrl(url)) return;
    if (isTauri()) {
        try {
            await invoke('open_external_url', { url });
        } catch (error) {
            console.error('Failed to open external URL', error);
        }
        return;
    }
    window.open(url, '_blank', 'noopener,noreferrer');
}

/** Click handler for `<a href="...">` elements. Keeps link semantics for
 *  right-click/copy while routing the actual navigation through Tauri. */
export function externalLinkHandler(event: MouseEvent): void {
    if (event.defaultPrevented || event.button !== 0) return;
    const anchor = event.currentTarget as HTMLAnchorElement | null;
    const url = anchor?.href;
    if (!url) return;
    event.preventDefault();
    void openExternalUrl(url);
}
