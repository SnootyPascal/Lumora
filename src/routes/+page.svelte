<script lang="ts">
	import { onMount } from 'svelte';
	import Logo from '$lib/components/Logo.svelte';
	import PhotosTab from '$lib/components/PhotosTab.svelte';
	import EditTab from '$lib/components/EditTab.svelte';
	import LooksTab from '$lib/components/LooksTab.svelte';
	import RetouchTab from '$lib/components/RetouchTab.svelte';
	import StylesTab from '$lib/components/StylesTab.svelte';
	import ConnectTab from '$lib/components/ConnectTab.svelte';
	import { listen } from '@tauri-apps/api/event';
	import { api, type Config, type LightroomState, type ShortcutResult, type StyleSummary } from '$lib/api';

	type Tab = 'photos' | 'edit' | 'looks' | 'retouch' | 'styles' | 'connect';
	const ATELIER = [
		{ id: 'looks', label: 'Color' },
		{ id: 'retouch', label: 'Masks' },
		{ id: 'edit', label: 'Send to Lightroom' }
	] as const;

	let tab = $state<Tab>('photos');
	let chosen = $state<string[]>([]);
	let config = $state<Config>({ style: null, look: null, retouch: [] });
	let styles = $state<StyleSummary[]>([]);
	let lr = $state<LightroomState>({
		connected: false,
		catalog: null,
		selected: [],
		seconds_ago: null,
		plugin_installed: false,
		can_replace_edits: false
	});

	let shortcut = $state<ShortcutResult | null>(null);
	let openedHandoff = $state(false);

	let inAtelier = $derived(ATELIER.some((tool) => tool.id === tab));
	let connection = $derived(lr.connected ? 'Connected' : lr.plugin_installed ? 'Offline' : 'Set up');

	function go(t: Tab) {
		if (t === 'edit') openedHandoff = true;
		tab = t;
		shortcut = null;
	}

	async function refresh() {
		[config, styles] = await Promise.all([api.getConfig(), api.listStyles()]);
	}

	async function save(next: Config) {
		config = next;
		await api.saveConfig(next);
	}

	onMount(() => {
		refresh();
		const poll = async () => (lr = await api.lightroomState());
		poll();
		const t = setInterval(poll, 2000);
		// The global edit shortcut fired: show the Edit tab so its progress or error is visible.
		const off = listen<ShortcutResult>('shortcut-edit', (e) => {
			go('edit');
			shortcut = e.payload;
			poll();
		});
		return () => {
			clearInterval(t);
			off.then((f) => f());
		};
	});
</script>

<div class="workspace">
	<header class="topbar">
		<button class="brand" onclick={() => go('photos')} aria-label="Lumora home">
			<Logo size={34} />
			<span>Lumora</span>
		</button>

		<nav aria-label="Workspace">
			<button class:active={tab === 'photos'} aria-current={tab === 'photos' ? 'page' : undefined} onclick={() => go('photos')}>Library</button>
			<button class:active={inAtelier} aria-current={inAtelier ? 'page' : undefined} onclick={() => !inAtelier && go('looks')}>Atelier</button>
			<button class:active={tab === 'styles'} aria-current={tab === 'styles' ? 'page' : undefined} onclick={() => go('styles')}>Style models</button>
		</nav>

		<button class="connection" class:active={tab === 'connect'} onclick={() => go('connect')} aria-current={tab === 'connect' ? 'page' : undefined}>
			<span class="dot" class:on={lr.connected} class:warn={!lr.connected && lr.plugin_installed}></span>
			<span>Lightroom <small>{connection}</small></span>
		</button>
	</header>

	<main>
		<div class="keep" class:hidden={tab !== 'photos'}>
			<PhotosTab {lr} bind:chosen {go} />
		</div>
		<section class="atelier" class:hidden={!inAtelier} aria-label="Atelier">
			<div class="workbar">
				<nav aria-label="Atelier tools">
					{#each ATELIER as tool}
						<button class:active={tab === tool.id} aria-current={tab === tool.id ? 'page' : undefined} onclick={() => go(tool.id)}>{tool.label}</button>
					{/each}
				</nav>
				<span class="selection">{chosen.length || lr.selected.length} selected</span>
			</div>
			<div class="workarea">
				{#if openedHandoff}
					<div class="keep" class:hidden={tab !== 'edit'}>
						<EditTab {config} {styles} {lr} {chosen} {shortcut} {go} />
					</div>
				{/if}
				{#if tab === 'looks'}
					<LooksTab {config} {save} {chosen} {lr} />
				{:else if tab === 'retouch'}
					<RetouchTab {config} {styles} {save} />
				{/if}
			</div>
		</section>
		{#if tab === 'styles'}
			<StylesTab {config} {styles} {save} {refresh} />
		{:else if tab === 'connect'}
			<ConnectTab {lr} />
		{/if}
	</main>
</div>

<style>
	.workspace { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100dvh; }
	.topbar {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
		align-items: center;
		min-height: 68px;
		padding: 0 var(--gutter);
		background: var(--panel);
		border-bottom: 1px solid var(--line);
	}
	.brand { display: inline-flex; gap: 12px; align-items: center; padding: 0; justify-self: start; }
	.brand span { font-family: var(--display-font); font-size: 30px; letter-spacing: -0.07em; line-height: 1; }
	nav { display: flex; align-items: stretch; white-space: nowrap; }
	.topbar nav { align-self: stretch; gap: 6px; }
	nav button { color: var(--muted); font-weight: 600; }
	.topbar nav button { padding: 0 18px; border-bottom: 2px solid transparent; }
	nav button:hover, nav button.active { color: var(--text); }
	.topbar nav button.active { border-bottom-color: var(--accent); }
	.connection {
		display: inline-flex;
		gap: 9px;
		align-items: center;
		justify-self: end;
		border: 1px solid var(--line);
		border-radius: 6px;
		padding: 6px 10px;
		white-space: nowrap;
		font-size: 13px;
	}
	.connection:hover, .connection.active { background: var(--card); border-color: var(--accent); }
	.connection small { margin-left: 5px; font-size: 11px; color: var(--muted); }
	main { overflow: auto; min-width: 0; }
	.keep, .atelier { height: 100%; }
	.hidden { display: none !important; }
	.atelier { display: grid; grid-template-rows: auto minmax(0, 1fr); }
	.workbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 9px var(--gutter);
		background: var(--bg);
		border-bottom: 1px solid var(--line);
	}
	.workbar nav { gap: 5px; }
	.workbar nav button { padding: 6px 12px; border-radius: 5px; }
	.workbar nav button.active { background: var(--accent-surface); color: var(--accent); }
	.selection { font-size: 12px; color: var(--muted); white-space: nowrap; }
	.workarea { overflow: auto; min-height: 0; min-width: 0; }
	@media (max-width: 680px) {
		.topbar { grid-template-columns: 1fr auto; row-gap: 6px; padding-top: 10px; }
		.topbar nav { grid-row: 2; grid-column: 1 / -1; overflow-x: auto; }
		.topbar nav button { padding: 9px 12px; }
		.connection small { display: none; }
	}
</style>
