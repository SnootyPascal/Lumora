<script lang="ts">
	import type { Config, StyleSummary } from '$lib/api';

	let { config, styles, save }: { config: Config; styles: StyleSummary[]; save: (c: Config) => Promise<void> } =
		$props();

	const OPTIONS = [
		{ id: 'subject', label: 'Brighten subject', text: 'Lifts the people in the frame a little so they stand out.' },
		{ id: 'background', label: 'Darken background', text: 'Pulls the background down slightly to match.' },
		{ id: 'skin', label: 'Smooth skin', text: 'Softens skin texture on faces without blurring eyes or hair.' },
		{ id: 'teeth', label: 'Whiten teeth', text: 'Brightens teeth and takes out yellow.' },
		{ id: 'eyes', label: 'Brighten eyes', text: 'Adds clarity and light to the whites and irises.' },
		{ id: 'sky', label: 'Deepen sky', text: 'Brings back highlight detail and color in skies.' }
	];

	let style = $derived(styles.find((s) => s.id === config.style) ?? styles[0]);

	function toggle(id: string) {
		const on = config.retouch.includes(id);
		save({ ...config, retouch: on ? config.retouch.filter((r) => r !== id) : [...config.retouch, id] });
	}
</script>

<div class="page">
	<header>
		<h2>Selective masks</h2>
		<p class="muted">Choose which masks Lightroom should create when it edits your photos.</p>
	</header>
	<div class="grid">
		{#each OPTIONS as o}
			{@const on = config.retouch.includes(o.id)}
			{@const learned = style?.retouch_learned.includes(o.id)}
			<button class="opt" aria-pressed={on} onclick={() => toggle(o.id)}>
				<span class="description">
					<strong>{o.label}</strong>
					<span class="muted">{o.text}</span>
					{#if learned}<span class="learned">From {style.name}</span>{/if}
				</span>
				<span class="switch" class:on aria-hidden="true"></span>
			</button>
		{/each}
	</div>
	<p class="muted small">
		Changes to retouch amounts reach Lightroom the next time it starts.
	</p>
</div>

<style>
	.page { padding: 28px var(--gutter); max-width: 1040px; margin: auto; }
	header h2 { font-size: clamp(32px, 5vw, 52px); }
	.grid { margin: 20px 0 12px; border-block: 1px solid var(--line); }
	.opt { display: flex; align-items: center; justify-content: space-between; gap: 20px; width: 100%; padding: 13px 10px; text-align: left; }
	.opt + .opt { border-top: 1px solid var(--line); }
	.opt:hover { background: var(--panel); }
	.description { display: grid; gap: 3px; }
	.learned { font-size: 12px; color: var(--accent); }
	.switch { width: 34px; height: 20px; border: 1px solid var(--line); border-radius: 12px; background: var(--panel); flex: none; position: relative; }
	.switch::after { content: ''; position: absolute; top: 3px; left: 3px; width: 12px; height: 12px; border-radius: 50%; background: var(--muted); transition: transform 0.15s; }
	.switch.on { border-color: var(--accent); background: var(--accent); }
	.switch.on::after { transform: translateX(14px); background: var(--on-accent); }
</style>
