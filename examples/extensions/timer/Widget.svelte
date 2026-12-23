<script>
  import { spawn } from 'node:child_process';
  import { readFileSync, rmSync, writeFileSync } from 'node:fs';
  import { join } from 'node:path';

  const { stateDir } = $props();

  // This program outlives the launcher. It stays quiet when the file holds another timer or none.
  const NOTIFY = 'sleep "$1"; [ "$(cat "$2")" = "$3" ] && notify-send --app-name=Timer "Time is up" "The timer of $4 minutes ended."';

  const file = $derived(join(stateDir, 'end'));
  let timer = $state.raw(read());
  let now = $state(Date.now());
  const left = $derived(timer ? Math.max(0, Math.ceil((timer.end - now) / 1000)) : 0);
  const clock = $derived(`${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`);

  const running = $derived(left > 0);

  $effect(() => {
    if (!running) return;
    const tick = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(tick);
  });

  function read() {
    try {
      const [end, minutes] = readFileSync(file, 'utf8').split(' ').map(Number);
      return end > Date.now() && minutes > 0 ? { end, minutes } : null;
    } catch {
      return null;
    }
  }

  function start(minutes) {
    now = Date.now();
    timer = { end: now + minutes * 60_000, minutes };
    const text = `${timer.end} ${minutes}`;
    writeFileSync(file, text);
    spawn('sh', ['-c', NOTIFY, 'timer', minutes * 60, file, text, minutes], { detached: true, stdio: 'ignore' }).unref();
  }

  function cancel() {
    rmSync(file, { force: true });
    timer = null;
  }
</script>

<div class="card">
  {#if running}
    <div class="row">
      <text class="clock">{clock}</text>
      <button class="button" aria-label="Cancel the timer" onclick={cancel}>
        <text class="label">Cancel</text>
      </button>
    </div>
    <div class="track">
      <div class="fill" style="width: {(left / (timer.minutes * 60)) * 100}%"></div>
    </div>
  {:else}
    <div class="head">
      <svg class="icon" src="icon:timer" />
      <text class="name">Timer</text>
    </div>
    <div class="choices">
      {#each [5, 15, 25] as minutes (minutes)}
        <button class="button" aria-label="Start a timer of {minutes} minutes" onclick={() => start(minutes)}>
          <text class="label">{minutes} min</text>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .card { display: flex; flex-direction: column; justify-content: center; gap: 12px; height: 100%; padding: 12px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .head { display: flex; align-items: center; gap: 8px; }
  .icon { width: 16px; height: 16px; color: var(--muted); }
  .name { font-size: var(--font); color: var(--muted); }
  .clock { font-size: var(--font-large); font-weight: 600; color: var(--text); }
  .choices { display: flex; gap: 6px; }
  .button { display: flex; align-items: center; justify-content: center; height: 28px; padding: 0 10px; border-radius: var(--radius); background-color: var(--element); cursor: pointer; }
  .button:hover { background-color: var(--hover); }
  .label { font-size: var(--font-small); color: var(--text); white-space: nowrap; }
  .track { display: flex; height: 6px; border-radius: 3px; background-color: var(--element); overflow: hidden; }
  .fill { height: 6px; border-radius: 3px; background-color: var(--accent); }
</style>
