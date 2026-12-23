import { AsyncLocalStorage } from 'node:async_hooks';
import { mkdirSync, readFileSync, realpathSync, watch } from 'node:fs';
import { registerHooks } from 'node:module';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inspect } from 'node:util';
import { mount, unmount } from 'svelte';
import { compileModule } from 'svelte/compiler';
import renderer, { commit, create_root, dispatch, set_auto_commit, set_css_vars, set_native, set_tab_navigation } from 'gpuix-svelte/renderer';

const DEBOUNCE_MS = 60;
const MAX_ERROR = 300;

const print = process.stdout.write.bind(process.stdout);
const send = (line) => print(JSON.stringify(line) + '\n');
process.stdout.write = process.stderr.write.bind(process.stderr);
process.stdout.on('error', () => process.exit());

const cards = new Map();
let versions = 0;
// The version of the card that started a callback, for an error with no line of a card in its stack.
const running = new AsyncLocalStorage();
const with_version = (version) => [...cards.values()].find((card) => card.version === version);

registerHooks({
  resolve(specifier, context, next) {
    if (/^gpuix-svelte(\/|$)/.test(specifier)) return next(specifier, { ...context, parentURL: import.meta.url });
    const version = /\?v=(\d+)$/.exec(context.parentURL)?.[1];
    if (!version || !/^(\.|\/|file:)/.test(specifier)) return next(specifier, context);
    const asked = new URL(specifier, context.parentURL);
    asked.search = `?v=${version}`;
    follow(with_version(+version), asked);
    const found = next(asked.href, context);
    follow(with_version(+version), new URL(found.url));
    return found;
  }
});

function follow(card, url) {
  if (!card) return;
  const file = fileURLToPath(url);
  const folder = dirname(file);
  card.files.add(file);
  if (card.watchers.has(folder)) return;
  try {
    const watcher = watch(folder, (_event, name) => {
      if (!name || !card.files.has(join(folder, name))) return;
      clearTimeout(card.timer);
      card.timer = setTimeout(load, DEBOUNCE_MS, card);
    });
    watcher.on('error', console.error);
    card.watchers.set(folder, watcher);
  } catch (error) {
    console.error(error);
  }
}

function fail(error, card) {
  const version = /^\s+at .*\?v=(\d+):\d+/m.exec(error?.stack)?.[1];
  card = with_version(+version) ?? card ?? with_version(running.getStore());
  let message = typeof error?.message === 'string' ? error.message : inspect(error);
  if (error?.start && error.filename) message = `${basename(error.filename)}:${error.start.line}:${error.start.column + 1} ${message.split('\n')[0]}`;
  const at = error?.code?.endsWith?.('_TYPESCRIPT_SYNTAX') && /^.*\/([^/?\n]+?)(?:\?v=\d+)?:(\d+)\n(?:.*\n)*?( *)\^/.exec(error.stack);
  if (at) message = `${at[1]}:${at[2]}:${at[3].length + 1} ${message}`;
  message = message.split(/\nhttps:\/\/svelte\.dev\/|\n\n\tin /)[0].replace(/\?v=\d+/g, '').slice(0, MAX_ERROR).toWellFormed();
  if (card?.error === message) return;
  console.error(card?.id ?? 'host', error);
  if (!card) return;
  card.error = message;
  send({ error: { id: card.id, message } });
}

function load(card) {
  const version = (card.version = ++versions);
  running.run(version, start, card, version);
}

async function start(card, version) {
  try {
    const { default: Widget } = await import(`${pathToFileURL(card.file)}?v=${version}`);
    if (card.version !== version) return;
    clear(card);
    card.target = renderer.createElement('div');
    renderer.setAttribute(card.target, 'style', 'display: flex; flex-direction: column; width: 100%; height: 100%');
    renderer.insert(root, card.target, null);
    const anchor = renderer.createComment('');
    renderer.insert(card.target, anchor, null);
    card.view = mount(Widget, { renderer, target: card.target, anchor, props: { stateDir: card.state } });
    commit();
    card.error = null;
    send({ card: { id: card.id, node: card.target.nativeId } });
  } catch (error) {
    if (card.version !== version) return;
    if (!card.view) clear(card);
    fail((error instanceof SyntaxError && syntax_error(card)) || error, card);
  }
}

// Node gives no file and no line for a syntax error in a module.
function syntax_error(card) {
  for (const filename of card.files) {
    if (!filename.endsWith('.js')) continue;
    try {
      compileModule(readFileSync(filename, 'utf8'), { filename });
    } catch (error) {
      if (error.code === 'js_parse_error') return error;
    }
  }
}

function clear(card) {
  if (!card.target) return;
  try {
    if (card.view) unmount(card.view).catch(console.error);
  } catch (error) {
    console.error(card.id, error);
  }
  renderer.remove(card.target);
  card.target = card.view = null;
}

function owner(node) {
  for (; node; node = nodes.get(node)?.parent) {
    for (const card of cards.values()) if (card.target?.nativeId === node) return card.version;
  }
}

function close(card) {
  cards.delete(card.id);
  card.version = 0;
  clearTimeout(card.timer);
  for (const watcher of card.watchers.values()) watcher.close();
  clear(card);
}

function show(widgets) {
  for (const card of cards.values()) {
    if (!widgets.some(({ id, file }) => id === card.id && file === card.asked)) close(card);
  }
  for (const { id, file } of widgets) {
    if (cards.has(id)) continue;
    const card = { id, asked: file, file, state: join(state, id), files: new Set(), watchers: new Map(), version: 0 };
    cards.set(id, card);
    try {
      mkdirSync(card.state, { recursive: true, mode: 0o700 });
      card.file = realpathSync(file);
      follow(card, pathToFileURL(card.file));
      load(card);
    } catch (error) {
      fail(error, card);
    }
  }
}

process.on('uncaughtException', (error) => fail(error));

const state = join(process.env.XDG_STATE_HOME || join(homedir(), '.local/state'), 'gpuishell/widgets');
const nodes = new Map();
set_native({
  applyBatch(json) {
    print(`{"batch":${json}}\n`);
    const gone = [];
    const destroy = (id) => {
      gone.push(id);
      nodes.get(id)?.children.forEach(destroy);
      nodes.delete(id);
    };
    for (const [op, id, child] of JSON.parse(json)) {
      if (op === 'createElement') nodes.set(id, { parent: null, children: new Set() });
      else if (op === 'appendChild' || op === 'insertBefore') {
        const node = nodes.get(child);
        nodes.get(node.parent)?.children.delete(child);
        node.parent = id;
        nodes.get(id).children.add(child);
      } else if (op === 'destroyElement') {
        nodes.get(nodes.get(id)?.parent)?.children.delete(id);
        destroy(id);
      }
    }
    return gone;
  }
});
set_auto_commit(true);
set_tab_navigation(false);
const root = create_root({ display: 'flex' }, null);

createInterface({ input: process.stdin })
  .on('line', (line) => {
    try {
      const { theme, widgets, event } = JSON.parse(line);
      if (theme) set_css_vars(theme);
      if (widgets) show(widgets);
      if (event) running.run(owner(event.elementId), dispatch, event);
    } catch (error) {
      fail(error);
    }
  })
  .on('close', () => {
    for (const card of cards.values()) close(card);
    process.exit();
  });
