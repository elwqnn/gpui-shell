<script>
  import { execFile, spawn } from 'node:child_process';
  import { fileURLToPath } from 'node:url';
  import { onDestroy } from 'svelte';

  const FIELD = '\x1f';
  const END = '\x1e';
  const FIELDS = ['playerInstance', 'status', 'title', 'artist', 'mpris:artUrl'];
  const format = FIELDS.map((name) => `{{${name}}}`).join(FIELD) + END;
  const MAX_BUFFER = 1 << 20;

  let track = $state(null);
  let message = $state('Nothing is playing');
  let buffer = '';

  const child = spawn('playerctl', ['--follow', 'metadata', '--format', format], { stdio: ['ignore', 'pipe', 'ignore'] });
  child.on('error', (error) => (message = error.code === 'ENOENT' ? 'playerctl is not installed' : error.message));
  child.on('exit', () => (track = null));
  child.stdout.setEncoding('utf8').on('data', read);
  onDestroy(() => child.kill());

  function read(text) {
    buffer += text;
    if (buffer.length > MAX_BUFFER) buffer = '';
    for (;;) {
      // playerctl prints an empty line when the last player goes away.
      if (buffer.startsWith('\n')) {
        track = null;
        buffer = buffer.slice(1);
        continue;
      }
      const end = buffer.indexOf(END + '\n');
      if (end === -1) return;
      const fields = buffer.slice(0, end).split(FIELD);
      buffer = buffer.slice(end + 2);
      if (fields.length !== FIELDS.length) continue;
      const [player, status, title, artist, art] = fields;
      track = { player, playing: status === 'Playing', title: title.slice(0, 200), artist: artist.slice(0, 200), cover: cover(art) };
    }
  }

  function cover(url) {
    if (/^https?:\/\//.test(url)) return url;
    try {
      return url.startsWith('file://') ? fileURLToPath(url) : null;
    } catch {
      return null;
    }
  }

  const run = (command) => execFile('playerctl', [`--player=${track.player}`, command], () => {});
</script>

<div class="card">
  {#if track}
    <div class="cover">
      {#if track.cover}
        <img class="art" src={track.cover} alt="" />
      {:else}
        <svg class="note" src="icon:music" />
      {/if}
    </div>
    <div class="side">
      <text class="title">{track.title || 'No title'}</text>
      <text class="artist">{track.artist || track.player}</text>
      <div class="buttons">
        <button class="button" aria-label="Previous" onclick={() => run('previous')}>
          <svg class="icon" src="icon:skip_back" />
        </button>
        <button class="button" aria-label={track.playing ? 'Pause' : 'Play'} onclick={() => run('play-pause')}>
          <svg class="icon main" src={track.playing ? 'icon:pause' : 'icon:play'} />
        </button>
        <button class="button" aria-label="Next" onclick={() => run('next')}>
          <svg class="icon" src="icon:skip_forward" />
        </button>
      </div>
    </div>
  {:else}
    <svg class="icon" src="icon:music" />
    <text class="empty">{message}</text>
  {/if}
</div>

<style>
  .card { display: flex; align-items: center; gap: 12px; height: 100%; padding: 12px; }
  .cover { display: flex; align-items: center; justify-content: center; flex-shrink: 0; width: 88px; height: 88px; border-radius: var(--radius); background-color: var(--element); overflow: hidden; }
  .art { width: 88px; height: 88px; border-radius: var(--radius); }
  .note { width: 24px; height: 24px; color: var(--muted); }
  .side { display: flex; flex-direction: column; flex-grow: 1; flex-basis: 0; min-width: 0; gap: 2px; }
  .title { font-size: var(--font); font-weight: 600; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { font-size: var(--font-small); color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .buttons { display: flex; gap: 4px; margin-top: 8px; margin-left: -8px; }
  .button { display: flex; align-items: center; justify-content: center; width: 32px; height: 28px; border-radius: var(--radius); cursor: pointer; }
  .button:hover { background-color: var(--hover); }
  .icon { width: 16px; height: 16px; flex-shrink: 0; color: var(--muted); }
  .main { color: var(--accent); }
  .empty { font-size: var(--font); color: var(--muted); }
</style>
