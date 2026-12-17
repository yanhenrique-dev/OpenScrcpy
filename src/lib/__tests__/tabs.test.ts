import { describe, expect, it, vi } from 'vitest';
import { handleTabListKeydown } from '../tabs';

function makeTabs() {
    const tablist = document.createElement('div');
    const tabs = [0, 1, 2].map(index => {
        const button = document.createElement('button');
        button.setAttribute('role', 'tab');
        button.textContent = `Tab ${index}`;
        tablist.appendChild(button);
        return button;
    });
    document.body.appendChild(tablist);
    return { tablist, tabs };
}

describe('handleTabListKeydown', () => {
    it('ignores unrelated keys', () => {
        const { tablist } = makeTabs();
        const select = vi.fn();
        const event = new KeyboardEvent('keydown', { key: 'Enter', cancelable: true });

        handleTabListKeydown(event, tablist, 0, select);

        expect(event.defaultPrevented).toBe(false);
        expect(select).not.toHaveBeenCalled();
        tablist.remove();
    });

    it('moves through tabs with arrows, Home and End', () => {
        const { tablist, tabs } = makeTabs();
        document.documentElement.dir = 'ltr';
        const select = vi.fn();

        const press = (key: string, index: number) => {
            const event = new KeyboardEvent('keydown', { key, cancelable: true });
            handleTabListKeydown(event, tablist, index, select);
            expect(event.defaultPrevented).toBe(true);
        };

        press('ArrowRight', 0);
        expect(select).toHaveBeenLastCalledWith(1);
        expect(tabs[1]).toHaveFocus();

        press('ArrowLeft', 0);
        expect(select).toHaveBeenLastCalledWith(2);

        press('Home', 2);
        expect(select).toHaveBeenLastCalledWith(0);

        press('End', 0);
        expect(select).toHaveBeenLastCalledWith(2);

        tablist.remove();
        document.documentElement.dir = '';
    });

    it('reverses horizontal arrows in RTL', () => {
        const { tablist } = makeTabs();
        document.documentElement.dir = 'rtl';
        const select = vi.fn();

        handleTabListKeydown(
            new KeyboardEvent('keydown', { key: 'ArrowRight', cancelable: true }),
            tablist,
            0,
            select
        );
        expect(select).toHaveBeenLastCalledWith(2);

        handleTabListKeydown(
            new KeyboardEvent('keydown', { key: 'ArrowLeft', cancelable: true }),
            tablist,
            0,
            select
        );
        expect(select).toHaveBeenLastCalledWith(1);

        tablist.remove();
        document.documentElement.dir = '';
    });
});
