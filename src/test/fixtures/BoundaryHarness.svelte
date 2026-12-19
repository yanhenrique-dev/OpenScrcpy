<script lang="ts">
    import ErrorBoundary from '../../components/ErrorBoundary.svelte';

    interface Props {
        shouldThrow?: boolean;
        message?: string;
    }
    let { shouldThrow = true, message = 'boom' }: Props = $props();

    function explode(): never {
        throw new Error(message);
    }
</script>

<ErrorBoundary>
    {#if shouldThrow}
        {explode()}
    {:else}
        <p>safe content</p>
    {/if}
</ErrorBoundary>
