<script lang="ts">
    import Modal from '../../components/Modal.svelte';

    interface Props {
        isOpen?: boolean;
        showPrimary?: boolean;
        onClose: () => void;
    }
    let { isOpen = true, showPrimary = false, onClose }: Props = $props();
</script>

<Modal {isOpen} {onClose} label="Dynamic focus dialog">
    <button>First</button>
    <button>Second</button>
    {#if showPrimary}
        <button data-autofocus>Primary</button>
    {/if}
</Modal>
