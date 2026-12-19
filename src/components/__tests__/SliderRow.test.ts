import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import SliderRow from '../SliderRow.svelte';

describe('SliderRow', () => {
    it('commits the draft value only on release', async () => {
        const onChange = vi.fn();
        render(SliderRow, {
            props: { label: 'Bitrate', value: 8, min: 1, max: 50, onChange }
        });

        const slider = screen.getByRole('slider', { name: 'Bitrate' });
        await fireEvent.input(slider, { target: { value: '12' } });
        expect(onChange).not.toHaveBeenCalled();
        expect(slider).toHaveAttribute('aria-valuetext', '12');

        await fireEvent.mouseUp(slider);
        expect(onChange).toHaveBeenCalledWith(12);
    });

    it('commits once on change and does not duplicate on blur', async () => {
        const onChange = vi.fn();
        render(SliderRow, {
            props: { label: 'Bitrate', value: 8, min: 1, max: 50, onChange }
        });

        const slider = screen.getByRole('slider', { name: 'Bitrate' });
        await fireEvent.input(slider, { target: { value: '12' } });
        await fireEvent.change(slider);

        expect(onChange).toHaveBeenCalledTimes(1);
        expect(onChange).toHaveBeenCalledWith(12);

        await fireEvent.mouseUp(slider);
        await fireEvent.blur(slider);
        expect(onChange).toHaveBeenCalledTimes(1);
    });

    it('commits on blur when the value changed without a pointer release', async () => {
        const onChange = vi.fn();
        render(SliderRow, {
            props: { label: 'Bitrate', value: 8, min: 1, max: 50, onChange }
        });

        const slider = screen.getByRole('slider', { name: 'Bitrate' });
        await fireEvent.input(slider, { target: { value: '15' } });
        await fireEvent.blur(slider);

        expect(onChange).toHaveBeenCalledTimes(1);
        expect(onChange).toHaveBeenCalledWith(15);
    });
});
