<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import { api, fileName, type CatalogPhoto, type LightroomState } from '$lib/api';

	type Tab = 'photos' | 'edit' | 'looks' | 'retouch' | 'styles' | 'connect';
	let {
		lr,
		chosen = $bindable(),
		go
	}: { lr: LightroomState; chosen: string[]; go: (t: Tab) => void } = $props();

	const FLAGS = [
		{ id: 1, label: 'Picks' },
		{ id: 0, label: 'Unflagged' },
		{ id: -1, label: 'Rejected' }
	];
	const LABEL_COLORS: Record<string, string> = {
		Red: '#e5484d',
		Yellow: '#f5c542',
		Green: '#46a758',
		Blue: '#3e8ee6',
		Purple: '#8e4ec6'
	};

	let catalog = $state<string | null>(null);
	let photos = $state<CatalogPhoto[]>([]);
	let loading = $state(false);
	let error = $state<string | null>(null);

	let flags = new SvelteSet<number>();
	let minRating = $state(0);
	let labels = new SvelteSet<string>();
	let folders = new SvelteSet<string>();
	let skipEdited = $state(true);
	let excluded = new SvelteSet<string>();

	let allFolders = $derived([...new Set(photos.map((p) => p.folder))].sort());
	let allLabels = $derived([...new Set(photos.map((p) => p.label).filter((l): l is string => !!l))].sort());
	let counts = $derived({
		1: photos.filter((p) => p.pick === 1).length,
		0: photos.filter((p) => p.pick === 0).length,
		[-1]: photos.filter((p) => p.pick === -1).length
	} as Record<number, number>);
	let edited = $derived(photos.filter((p) => p.already_edited).length);

	let matches = $derived(
		photos.filter(
			(p) =>
				p.exists &&
				flags.has(p.pick) &&
				p.rating >= minRating &&
				(labels.size === 0 || (p.label !== null && labels.has(p.label))) &&
				(folders.size === 0 || folders.has(p.folder)) &&
				!(skipEdited && p.already_edited)
		)
	);

	$effect(() => {
		chosen = matches.filter((p) => !excluded.has(p.path)).map((p) => p.path);
	});

	async function load() {
		loading = true;
		error = null;
		try {
			const r = await api.catalogPhotos(null);
			const first = catalog !== r.catalog;
			catalog = r.catalog;
			photos = r.photos;
			if (first) {
				// Start from the cull: picks if there are any, otherwise everything not rejected.
				flags.clear();
				if (photos.some((p) => p.pick === 1)) flags.add(1);
				else (flags.add(1), flags.add(0));
				labels.clear();
				folders.clear();
				excluded.clear();
				minRating = 0;
			}
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	// Load when Lightroom reports a catalog, and again if it switches catalogs.
	$effect(() => {
		if (lr.catalog && lr.catalog !== catalog && !loading) load();
	});

	function toggle<T>(set: SvelteSet<T>, v: T) {
		if (set.has(v)) set.delete(v);
		else set.add(v);
	}

	// Thumbnails load only once their tile scrolls into view.
	const thumbs = $state<Record<string, string>>({});
	function lazy(node: HTMLElement, path: string) {
		const io = new IntersectionObserver(
			(entries) => {
				if (!entries[0].isIntersecting || thumbs[path]) return;
				io.disconnect();
				api.thumbnail(path).then((url) => (thumbs[path] = url)).catch(() => {});
			},
			{ rootMargin: '400px' }
		);
		io.observe(node);
		return { destroy: () => io.disconnect() };
	}
</script>

<div class="page" class:has-error={!!error}>
	<header>
		<div>
			<h2>Photo library</h2>
			{#if catalog}<p class="muted catalog">{fileName(catalog)} <span>·</span> {photos.length} photos</p>{/if}
		</div>
		{#if lr.catalog}
			<button class="btn" onclick={load} disabled={loading}>{loading ? 'Reading…' : 'Refresh catalog'}</button>
		{/if}
	</header>

	{#if error}<div class="card err">{error}</div>{/if}

	{#if photos.length}
		<div class="library">
			<aside class="filters" aria-label="Photo filters">
				<h3>Filters</h3>
				<div class="group">
					<span class="label">Flags</span>
					{#each FLAGS as f}
						<button class="chip" class:on={flags.has(f.id)} aria-pressed={flags.has(f.id)} onclick={() => toggle(flags, f.id)}>
							{f.label} <span class="n">{counts[f.id]}</span>
						</button>
					{/each}
				</div>
				<div class="group">
					<span class="label">Stars</span>
					{#each [0, 1, 2, 3, 4, 5] as r}
						<button class="chip" class:on={minRating === r} aria-pressed={minRating === r} onclick={() => (minRating = r)}>
							{r === 0 ? 'Any' : `${'★'.repeat(r)}+`}
						</button>
					{/each}
				</div>
				{#if allLabels.length}
					<div class="group">
						<span class="label">Label</span>
						{#each allLabels as l}
							<button class="chip" class:on={labels.has(l)} aria-pressed={labels.has(l)} onclick={() => toggle(labels, l)}>
								<span class="swatch" style:background={LABEL_COLORS[l] ?? 'var(--muted)'}></span>{l}
							</button>
						{/each}
					</div>
				{/if}
				{#if allFolders.length > 1}
					<div class="group">
						<span class="label">Folder</span>
						{#each allFolders as f}
							<button class="chip" class:on={folders.has(f)} aria-pressed={folders.has(f)} onclick={() => toggle(folders, f)}>
								{f.replace(/\/$/, '') || 'Top level'}
							</button>
						{/each}
					</div>
				{/if}
				{#if edited}
					<label class="group check">
						<input type="checkbox" bind:checked={skipEdited} />
						<span>Hide previously edited ({edited})</span>
					</label>
				{/if}
			</aside>

			<div class="grid" aria-label="Matching photos">
				{#each matches as p (p.path)}
					{@const off = excluded.has(p.path)}
					<button
						class="tile"
						class:off
						aria-pressed={!off}
						use:lazy={p.path}
						onclick={() => toggle(excluded, p.path)}
						title={off ? 'Left out. Click to include.' : 'Click to leave this photo out.'}
					>
						<span class="image">
							{#if thumbs[p.path]}<img src={thumbs[p.path]} alt="" />{/if}
							<span class="pick" aria-hidden="true">{off ? '+' : '✓'}</span>
						</span>
						<span class="meta">
							<span class="name">{p.name}</span>
							{#if p.label}<span class="swatch" style:background={LABEL_COLORS[p.label] ?? 'var(--muted)'}></span>{/if}
							{#if p.rating}<span>{'★'.repeat(p.rating)}</span>{/if}
						</span>
					</button>
				{:else}
					<p class="muted none">No photos match these filters.</p>
				{/each}
			</div>
		</div>
	{:else if !error}
		<section class="empty">
			<div class="contact-sheet" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
			<h3>{loading ? 'Reading catalog…' : catalog ? 'No photos found' : 'Open a Lightroom catalog'}</h3>
			{#if !loading && !catalog}
				<p class="muted">Open a catalog in Lightroom Classic to see your photos here.</p>
				<button class="btn" onclick={() => go('connect')}>Lightroom connection</button>
			{/if}
		</section>
	{/if}

	<footer class="bar">
		<div>
			<strong>{chosen.length} photo{chosen.length === 1 ? '' : 's'} chosen</strong>
			{#if excluded.size}<span class="muted small"> · {excluded.size} left out by hand</span>{/if}
		</div>
		<button class="btn primary" disabled={!chosen.length} onclick={() => go('looks')}>Open in Atelier <span aria-hidden="true">↗</span></button>
	</footer>
</div>

<style>
	.page {
		min-height: 100%;
		height: 100%;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
	}
	header, .bar {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		padding: 18px var(--gutter);
	}
	header { border-bottom: 1px solid var(--line); }
	header h2 { font-size: clamp(32px, 4vw, 52px); line-height: 1; }
	.catalog { margin-top: 8px; overflow-wrap: anywhere; }
	.catalog span { margin: 0 3px; }
	.page.has-error { grid-template-rows: auto auto minmax(0, 1fr) auto; }
	.has-error .bar { grid-row: 4; }
	.err { margin: 12px var(--gutter); color: var(--rose); }
	.library { display: grid; grid-template-columns: minmax(0, 1fr) 235px; min-height: 0; }
	.filters {
		grid-column: 2;
		grid-row: 1;
		overflow: auto;
		background: var(--panel);
		border-left: 1px solid var(--line);
		padding: 19px 18px;
	}
	.filters h3 { font-size: 15px; }
	.group { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; padding: 14px 0; }
	.group + .group { border-top: 1px solid var(--line); }
	.label { flex-basis: 100%; color: var(--muted); font-size: 12px; margin-bottom: 3px; }
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		padding: 3px 6px;
		border: 1px solid var(--line);
		border-radius: 4px;
		font-size: 11px;
		overflow-wrap: anywhere;
		text-align: left;
	}
	.chip:hover, .chip.on { border-color: var(--accent); }
	.chip.on { color: var(--accent); background: var(--accent-surface); }
	.n { color: var(--muted); }
	.swatch { flex: none; width: 7px; height: 7px; border-radius: 2px; display: inline-block; }
	.check { font-size: 12px; cursor: pointer; }
	.check input { accent-color: var(--accent); margin: 0; }
	.grid {
		grid-column: 1;
		grid-row: 1;
		min-width: 0;
		overflow: auto;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(158px, 1fr));
		grid-auto-rows: max-content;
		gap: 12px;
		align-content: start;
		padding: 18px var(--gutter);
	}
	.tile {
		display: block;
		width: 100%;
		min-width: 0;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--panel);
		overflow: hidden;
	}
	.tile:hover { border-color: var(--accent); }
	.image { position: relative; display: block; width: 100%; aspect-ratio: 4 / 3; background: var(--well); }
	.image img { display: block; width: 100%; height: 100%; object-fit: contain; }
	.tile.off img { opacity: 0.4; }
	.pick {
		position: absolute;
		top: 7px;
		right: 7px;
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		border-radius: 4px;
		background: var(--accent);
		color: var(--on-accent);
		font-size: 13px;
	}
	.tile.off .pick { background: var(--panel); color: var(--muted); }
	.meta { display: flex; align-items: center; gap: 5px; padding: 6px 8px; font-size: 11px; }
	.name { margin-right: auto; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
	.none { grid-column: 1 / -1; }
	.bar { grid-row: 3; border-top: 1px solid var(--line); background: var(--panel); padding-block: 10px; }
	.empty { display: grid; align-content: center; justify-items: center; text-align: center; gap: 10px; padding: 24px; }
	.empty h3 { font-family: var(--display-font); font-weight: 400; font-size: clamp(25px, 4vw, 38px); }
	.contact-sheet {
		display: grid;
		grid-template-columns: repeat(2, 24px);
		grid-template-rows: repeat(2, 17px);
		gap: 4px;
		padding: 9px;
		border-block: 1px solid var(--line);
		margin-bottom: 11px;
	}
	.contact-sheet i { border: 1px solid var(--accent-muted); border-radius: 2px; }
	.contact-sheet i:first-child { background: var(--accent-surface); border-color: var(--accent); }
	@media (max-width: 740px) {
		.library { grid-template-columns: minmax(0, 1fr) 166px; }
		.filters { padding: 12px; }
		.grid { grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 8px; }
	}
	@media (max-width: 470px) {
		.library { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
		.filters { grid-column: 1; max-height: 148px; border-left: 0; border-bottom: 1px solid var(--line); }
		.grid { grid-row: 2; }
	}
</style>
