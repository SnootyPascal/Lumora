<script lang="ts">
	import { onMount } from 'svelte';
	import Preview from './Preview.svelte';
	import { api, fileName, spread, type Config, type LightroomState, type LookSummary, type Prediction } from '$lib/api';
	import { previewParams } from '$lib/blend';

	let {
		config,
		save,
		chosen = [],
		lr
	}: {
		config: Config;
		save: (c: Config) => Promise<void>;
		/** Photos chosen on the Photos screen, in capture order. */
		chosen?: string[];
		lr: LightroomState;
	} = $props();

	let looks = $state<LookSummary[]>([]);
	let query = $state('');
	let samples = $state<string[]>([]);
	let thumbs = $state<Record<string, string>>({});
	let current = $state<string | null>(null);
	let url = $state<string | null>(null);
	let predictions: Record<string, Prediction> = {};
	let prediction = $state<Prediction | null>(null);

	// The look being previewed; starts as the saved one.
	let picked = $state<LookSummary | null>(null);
	let amount = $state(1);
	let params = $state<Record<string, unknown> | null>(null);
	let applyStyle = $state(true);
	let compare = $state(false);
	let note = $state<string | null>(null);
	let folder = $state<string | null>(null);

	let matches = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return looks.filter((l) => !q || l.name.toLowerCase().includes(q) || l.group.toLowerCase().includes(q));
	});
	let builtin = $derived(matches.filter((l) => l.builtin));
	// The photographer's own presets, by Lightroom group, alphabetically.
	let groups = $derived.by(() => {
		const m = new Map<string, LookSummary[]>();
		for (const l of matches) {
			if (l.builtin) continue;
			const g = l.group || 'Other';
			if (!m.has(g)) m.set(g, []);
			m.get(g)!.push(l);
		}
		return [...m.entries()].sort(([a], [b]) => a.localeCompare(b));
	});
	let ownCount = $derived(looks.filter((l) => !l.builtin).length);

	let dirty = $derived(
		(picked?.uuid ?? null) !== (config.look?.uuid ?? null) ||
			(picked != null && Math.abs(amount - (config.look?.amount ?? 1)) > 0.005)
	);

	onMount(async () => {
		looks = await api.listLooks();
		api.presetsFolder().then((f) => (folder = f));
		if (config.look) {
			picked = looks.find((l) => l.uuid === config.look!.uuid) ?? null;
			amount = config.look.amount;
		}
		// Spread across the whole shoot so the look can be judged as the light
		// changes through the day. Prefer the Photos screen's choice, then a big
		// Lightroom selection, then the style's training catalog.
		const source = chosen.length ? chosen : lr.selected.length > 1 ? lr.selected : [];
		if (source.length) {
			samples = spread(source);
		} else {
			try {
				samples = await api.samplePhotos(config.style, 10);
			} catch {
				note = 'Learn a style first to preview looks on your own photos.';
			}
		}
		if (samples[0]) show(samples[0]);
		for (const s of samples) {
			api.loadPreview(s, 220).then((p) => (thumbs[s] = p.url)).catch(() => {});
		}
	});

	async function show(path: string) {
		current = path;
		url = null;
		prediction = predictions[path] ?? null;
		const [p, pred] = await Promise.all([
			api.loadPreview(path, 1600).catch(() => null),
			predictions[path] ? Promise.resolve(predictions[path]) : api.predictOne(path, config.style).catch(() => null)
		]);
		if (current !== path) return;
		url = p?.url ?? null;
		if (pred) predictions[path] = pred;
		prediction = pred;
	}

	$effect(() => {
		const l = picked;
		params = null;
		if (l) api.lookParams(l.path).then((p) => picked === l && (params = p));
	});

	function pick(l: LookSummary | null) {
		picked = l;
	}

	async function use() {
		await save({
			...config,
			look: picked ? { uuid: picked.uuid, name: picked.name, path: picked.path, amount } : null
		});
	}
</script>

<div class="page">
	<section class="viewer">
		<div class="pv">
			<Preview {url} params={previewParams(applyStyle ? prediction : null, params, amount)} {compare} />
		</div>
		<div class="strip">
			{#each samples as s}
				<button class="thumb" class:on={s === current} onclick={() => show(s)} title={fileName(s)}>
					{#if thumbs[s]}<img src={thumbs[s]} alt="" />{/if}
				</button>
			{/each}
		</div>
		{#if note}<p class="muted small">{note}</p>{/if}
	</section>

	<section class="controls" aria-label="Look settings">
		<h2>Color treatment</h2>
		<h3>{picked ? picked.name : 'No look'}</h3>
		{#if picked}
			<p class="muted small source">
				{picked.builtin ? 'Built into Lumora' : `From your Lightroom presets · ${picked.group || 'Other'}`}
			</p>
		{/if}
		{#if picked?.has_table}
			<p class="muted small">
				This look includes a color table (LUT). The preview shows its sliders; Lightroom adds the color table.
			</p>
		{/if}
		<label class="slider">
			<span>Strength <b>{Math.round(amount * 100)}%</b></span>
			<input type="range" min="0" max="1" step="0.01" bind:value={amount} disabled={!picked} />
		</label>
		<label class="check"><input type="checkbox" bind:checked={applyStyle} /> Include my style's corrections</label>
		<label class="check"><input type="checkbox" bind:checked={compare} /> Before / after</label>
		<button class="btn primary" disabled={!dirty} onclick={use}>
			{dirty ? 'Use this look' : 'In use'}
		</button>
	</section>
	<section class="palette" aria-label="Look collection">
		<div class="palette-head">
			<h3>Look collection</h3>
			<input type="search" aria-label="Search looks" placeholder="Search looks" bind:value={query} />
		</div>
		<div class="list">
			<button class="look" class:on={!picked} aria-pressed={!picked} onclick={() => pick(null)}>No look</button>
			{#if builtin.length}
				<div class="section">
					<p>Lumora looks</p>
					<div class="swatches">
						{#each builtin as l (l.uuid)}
							<button class="look" class:on={picked?.uuid === l.uuid} aria-pressed={picked?.uuid === l.uuid} onclick={() => pick(l)}>{l.name}{l.has_table ? ' · LUT' : ''}</button>
						{/each}
					</div>
				</div>
			{/if}
			{#each groups as [group, items] (group)}
				<div class="section">
					<p>{group}</p>
					<div class="swatches">
						{#each items as l (l.path)}
							<button class="look" class:on={picked?.uuid === l.uuid} aria-pressed={picked?.uuid === l.uuid} onclick={() => pick(l)}>{l.name}{l.has_table ? ' · LUT' : ''}</button>
						{/each}
					</div>
				</div>
			{/each}
			{#if !looks.length}<p class="muted small">Install the Lightroom plug-in to add Lumora's starter looks.</p>{/if}
		</div>
		<details class="about">
			<summary>Importing presets</summary>
			<p>Import .xmp presets in Lightroom Classic under Develop › Presets › + › Import Presets. Reopen Color to refresh the collection. {ownCount} imported presets available.</p>
			{#if folder}<p class="mono">{folder}</p>{/if}
		</details>
	</section>
</div>

<style>
	.page {
		min-height: 100%;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(232px, 26%);
		grid-template-rows: minmax(350px, 1fr) auto;
	}
	.viewer { min-width: 0; display: flex; flex-direction: column; padding: 18px var(--gutter); gap: 10px; background: var(--well); }
	.pv { flex: 1; min-height: 260px; }
	.strip { display: flex; gap: 6px; overflow-x: auto; }
	.thumb {
		flex: none;
		width: 70px;
		height: 47px;
		border: 1px solid var(--line);
		border-radius: 4px;
		overflow: hidden;
		background: var(--panel);
		padding: 0;
	}
	.thumb.on { border-color: var(--accent); }
	.thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
	.controls {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 12px;
		padding: 20px;
		border-left: 1px solid var(--line);
		background: var(--panel);
	}
	.controls h2 { font-size: clamp(26px, 3vw, 37px); line-height: 1.1; }
	.source { margin-top: -7px; }
	.slider span { display: flex; justify-content: space-between; }
	.check { display: flex; gap: 7px; align-items: center; font-size: 13px; }
	.check input { accent-color: var(--accent); }
	.palette { grid-column: 1 / -1; padding: 12px var(--gutter) 16px; border-top: 1px solid var(--line); }
	.palette-head { display: flex; gap: 12px; align-items: center; justify-content: space-between; margin-bottom: 10px; }
	.palette-head input { max-width: 210px; }
	.list {
		max-height: 152px;
		overflow: auto;
		display: grid;
		align-items: start;
		justify-items: start;
		gap: 6px;
		padding: 4px;
	}
	.section { width: 100%; padding: 6px 0; border-top: 1px solid var(--line); }
	.section p { margin-bottom: 5px; font-size: 11px; color: var(--muted); }
	.swatches { display: flex; flex-wrap: wrap; gap: 5px; }
	.look { padding: 4px 8px; border: 1px solid var(--line); border-radius: 4px; background: var(--panel); font-size: 12px; }
	.look:hover, .look.on { border-color: var(--accent); }
	.look.on { background: var(--accent-surface); color: var(--accent); }
	.about { padding-top: 8px; color: var(--muted); font-size: 12px; }
	.about summary { cursor: pointer; }
	.about p { margin-top: 6px; overflow-wrap: anywhere; }
	@media (max-width: 660px) {
		.page { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto; }
		.controls { border-left: 0; border-top: 1px solid var(--line); }
	}
</style>
