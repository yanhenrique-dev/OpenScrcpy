/** Roving-tabindex keyboard navigation shared by the segmented tablists.
 *  Horizontal arrows follow the document direction (RTL swaps Left/Right). */
export function handleTabListKeydown(
    event: KeyboardEvent,
    tablist: HTMLElement | null | undefined,
    selectedIndex: number,
    selectIndex: (index: number) => void
): void {
    if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) return;
    const tabs = Array.from(
        tablist?.querySelectorAll<HTMLButtonElement>('[role="tab"]:not([disabled])') ?? []
    );
    if (tabs.length === 0) return;
    event.preventDefault();

    const rtl =
        (typeof document !== 'undefined' && document.documentElement.dir === 'rtl') ||
        (typeof getComputedStyle === 'function' &&
            tabs[0] !== undefined &&
            getComputedStyle(tabs[0]).direction === 'rtl');
    const current =
        selectedIndex >= 0 && selectedIndex < tabs.length ? selectedIndex : 0;
    let next = current;
    if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = tabs.length - 1;
    else if (event.key === 'ArrowRight') {
        next = (current + (rtl ? -1 : 1) + tabs.length) % tabs.length;
    } else {
        next = (current + (rtl ? 1 : -1) + tabs.length) % tabs.length;
    }
    selectIndex(next);
    tabs[next]?.focus();
}
