<script>
  import { statfsSync } from 'node:fs';
  import { cpus, freemem, totalmem } from 'node:os';
  import { onDestroy } from 'svelte';

  const PERIOD_MS = 2000;
  const FIRST_MS = 300;

  let before = cpu_times();
  let rows = $state([
    { name: 'CPU', value: 0 },
    { name: 'Memory', value: memory() },
    { name: 'Disk', value: disk() }
  ]);

  let timer = setTimeout(update, FIRST_MS);
  onDestroy(() => clearTimeout(timer));

  function update() {
    timer = setTimeout(update, PERIOD_MS);
    const now = cpu_times();
    const total = now.total - before.total;
    rows[0].value = total > 0 ? 1 - (now.idle - before.idle) / total : 0;
    before = now;
    rows[1].value = memory();
    rows[2].value = disk();
  }

  function cpu_times() {
    let idle = 0;
    let total = 0;
    for (const { times } of cpus()) {
      idle += times.idle;
      total += times.user + times.nice + times.sys + times.idle + times.irq;
    }
    return { idle, total };
  }

  function memory() {
    return 1 - freemem() / totalmem();
  }

  function disk() {
    const { blocks, bfree, bavail } = statfsSync('/');
    const used = blocks - bfree;
    return used / (used + bavail);
  }

  const percent = (value) => Math.min(100, Math.max(0, Math.round(value * 100) || 0));
  const color = (value) => (value >= 90 ? 'var(--error)' : value >= 75 ? 'var(--warning)' : 'var(--accent)');
</script>

<div class="card">
  {#each rows as row (row.name)}
    {@const value = percent(row.value)}
    <div class="row">
      <text class="name">{row.name}</text>
      <div class="track">
        <div class="fill" style="width: {value}%; background-color: {color(value)}"></div>
      </div>
      <text class="value">{value} %</text>
    </div>
  {/each}
</div>

<style>
  .card { display: flex; flex-direction: column; justify-content: center; gap: 10px; height: 100%; padding: 12px; }
  .row { display: flex; align-items: center; gap: 10px; }
  .name { width: 60px; flex-shrink: 0; font-size: var(--font-small); color: var(--muted); }
  .track { display: flex; flex-grow: 1; flex-basis: 0; height: 6px; border-radius: 3px; background-color: var(--element); overflow: hidden; }
  .fill { height: 6px; border-radius: 3px; }
  .value { width: 44px; flex-shrink: 0; font-size: var(--font-small); color: var(--text); text-align: right; }
</style>
