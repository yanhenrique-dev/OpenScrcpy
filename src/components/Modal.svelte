<script lang="ts">
    import type { Snippet } from 'svelte';

    interface Props {
        isOpen: boolean;
        onClose: () => void;
        label?: string;
        labelledById?: string;
        describedById?: string;
        zIndex?: number;
        backdropStyle?: string;
        overlayClassName?: string;
        panelClassName?: string;
        panelStyle?: string;
        initialFocusRef?: HTMLElement | null;
        closeOnBackdrop?: boolean;
        closeOnEscape?: boolean;
        children: Snippet;
    }

    let {
        isOpen,
        onClose,
        label,
        labelledById,
        describedById,
        zIndex = 300,
        backdropStyle,
        overlayClassName = '',
        panelClassName = '',
        panelStyle,
        initialFocusRef,
        closeOnBackdrop = true,
        closeOnEscape = true,
        children
    }: Props = $props();

    let dialogRef = $state<HTMLDivElement>();
    const FOCUSABLE =
        'a[href], button:not([disabled]):not([tabindex="-1"]), textarea, input, select, [tabindex]:not([tabindex="-1"])';

    $effect(() => {
        if (!isOpen) return;
        const dialog = dialogRef;
        if (!dialog) return;
        const previouslyFocused = document.activeElement as HTMLElement | null;

        const findFocusTarget = (): HTMLElement | null =>
            initialFocusRef ??
            dialog.querySelector<HTMLElement>('[data-autofocus]:not([disabled])') ??
            dialog.querySelector<HTMLElement>(FOCUSABLE) ??
            dialog;

        const isUsableFocus = (active: HTMLElement | null): boolean =>
            !!active &&
            active !== document.body &&
            dialog.contains(active) &&
            !(active as HTMLButtonElement).disabled &&
            active.getAttribute('aria-disabled') !== 'true';

        let autoFocused: HTMLElement | null = null;
        const focusTarget = (force = false) => {
            const target = findFocusTarget();
            if (!target) return;
            const active = document.activeElement as HTMLElement | null;
            if (!force && isUsableFocus(active)) {
                // Keep the user's focus unless the dialog has a different
                // autofocus target and focus is still on our initial pick.
                if (active !== autoFocused || active === target) return;
                if (!target.hasAttribute('data-autofocus')) return;
            }
            target.focus();
            autoFocused = document.activeElement as HTMLElement | null;
        };

        focusTarget(true);

        let observer: MutationObserver | null = null;
        const onUserInteraction = () => {
            autoFocused = null;
        };
        dialog.addEventListener('pointerdown', onUserInteraction);
        dialog.addEventListener('keydown', onUserInteraction);
        if (typeof MutationObserver !== 'undefined') {
            observer = new MutationObserver(() => {
                if (!dialog.isConnected) return;
                const active = document.activeElement as HTMLElement | null;
                if (!isUsableFocus(active)) {
                    focusTarget(true);
                    return;
                }
                if (active === autoFocused) focusTarget();
            });
            observer.observe(dialog, {
                childList: true,
                subtree: true,
                attributes: true,
                attributeFilter: ['data-autofocus', 'disabled']
            });
        }

        return () => {
            observer?.disconnect();
            dialog.removeEventListener('pointerdown', onUserInteraction);
            dialog.removeEventListener('keydown', onUserInteraction);
            previouslyFocused?.focus?.();
        };
    });

    $effect(() => {
        if (!isOpen) return;
        const previousOverflow = document.body.style.overflow;
        document.body.style.overflow = 'hidden';
        return () => {
            document.body.style.overflow = previousOverflow;
        };
    });

    function handleKeyDown(e: KeyboardEvent) {
        if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            if (closeOnEscape) onClose();
            return;
        }
        if (e.key !== 'Tab') return;
        const dialog = dialogRef;
        if (!dialog) return;
        const focusables = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
        if (focusables.length === 0) return;
        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        if (e.shiftKey && document.activeElement === first) {
            e.preventDefault();
            last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
            e.preventDefault();
            first.focus();
        }
    }
</script>

{#if isOpen}
    <div
        class="fixed inset-0 flex items-center justify-center overscroll-contain {overlayClassName}"
        role="dialog"
        aria-modal="true"
        aria-label={label}
        aria-labelledby={labelledById}
        aria-describedby={describedById}
        tabindex={-1}
        onkeydown={handleKeyDown}
        bind:this={dialogRef}
        style="z-index: {zIndex}; outline: none"
    >
        <button
            type="button"
            tabindex="-1"
            aria-hidden="true"
            class="absolute inset-0 border-0 p-0"
            style={backdropStyle ?? 'background: rgba(0, 0, 0, 0.4)'}
            onclick={closeOnBackdrop ? onClose : undefined}
        ></button>

        <div class="ds-card relative shadow-xl ds-fade-in {panelClassName}" style={panelStyle}>
            {@render children()}
        </div>
    </div>
{/if}
