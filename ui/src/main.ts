import './app.css';
import './lib/glass/liquid.css';
import { mount, tick, type Component } from 'svelte';
import { createBridge } from './lib/bridge';
import { reportLoaded } from './lib/loaded';
import { connectState } from './lib/state.svelte';
import { startTaste } from './lib/taste.svelte';
import type { SurfaceName } from './lib/types';

// One page serves every surface. The core opens each window with `?surface=<name>`; a plain
// browser with no parameter gets the stage, which previews all of them on a stand-in desktop.

type Loader = () => Promise<{ default: Component }>;

const surfaces: Partial<Record<SurfaceName, Loader>> = {
  stage: () => import('./surfaces/stage/Stage.svelte'),
  bar: () => import('./surfaces/bar/Bar.svelte'),
  dock: () => import('./surfaces/dock/Dock.svelte'),
  panel: () => import('./surfaces/panel/Panel.svelte'),
  previews: () => import('./surfaces/previews/Previews.svelte'),
  switcher: () => import('./surfaces/switcher/Switcher.svelte'),
  quick: () => import('./surfaces/quick/Quick.svelte'),
  search: () => import('./surfaces/search/Search.svelte'),
  grid: () => import('./surfaces/grid/Grid.svelte'),
  overview: () => import('./surfaces/overview/Overview.svelte'),
  settings: () => import('./surfaces/settings/Settings.svelte'),
};

async function start(): Promise<void> {
  const asked = new URLSearchParams(location.search).get('surface');
  if (asked !== null && !(asked in surfaces)) throw new Error(`Unknown surface: ${asked}`);
  const name = (asked ?? 'stage') as SurfaceName;
  document.documentElement.dataset.surface = name;
  // The scheme goes on the body, not the root: a frame whose root colour scheme differs from its
  // host's gets an opaque background, and these pages must stay see-through.
  document.body.dataset.scheme = 'dark';

  // These are shell surfaces, not web pages: no browser menu, no dropping files to navigate.
  window.addEventListener('contextmenu', (e) => e.preventDefault());
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => e.preventDefault());

  const bridge = await createBridge(name);
  // The stage hosts the stand-in core, so it connects once that is running.
  if (name !== 'stage') await connectState(bridge);
  // What the person likes (keeping still, the accent colour) goes on the root element, for the stylesheets, before the surface is mounted so that
  // nothing is drawn in the colours of before; it follows the state from here on.
  startTaste();

  const { default: Surface } = await surfaces[name]!();
  mount(Surface, { target: document.getElementById('app')! });

  // The core keeps the Windows taskbar where it is until the bar and the dock both say they are
  // alive. By now this page has run, its state has arrived and the surface is mounted (the
  // listeners it sets up when it mounts are asked for in the same breath; `tick` lets them run).
  // It is not a promise that a frame has been drawn: the window is hidden until the core shows it.
  // A failure here must not reach the handler below, which would replace the page with the error
  // text; the core's own limit deals with a page that never gets to say so. `reportLoaded` says
  // nothing for the surfaces the core does not wait for.
  await reportLoaded(name, (command) => bridge.invoke(command), tick, (error) => console.error(error));
}

start().catch((error: unknown) => {
  console.error(error);
  document.body.textContent = error instanceof Error ? error.message : String(error);
});
