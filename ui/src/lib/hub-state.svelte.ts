import { tick, untrack } from 'svelte';
import type { Attachment } from 'svelte/attachments';
import { bridge } from './bridge';
import {
  ACTIONS,
  QUICK_PAGES,
  blocksOf,
  connectionsOf,
  heldNote,
  quickOf,
  readingsOf,
  refusedNote,
  type Block,
  type Connection,
  type Note,
  type PageId,
  type Quick,
  type Radio,
  type Reading,
} from './hub';
import { shell } from './state.svelte';
import type { HubSwitch, PanelPage, Settings, SystemStatus } from './types';

/** The pages that have a tab when the person has the day as one in the hub: the controls and the day. */
export type TabPage = PanelPage['page'];
type Page = TabPage | 'sound';

/** What the hub was opened with: the panel's number, and the page to begin with, which is the controls when nothing is said. */
export interface Asked {
  token: number;
  page?: 'today';
}

/** How long the status may take to agree with a radio that was switched. Then the place shows what is so. */
export const SETTLE = 4000;
/** How long the page about sound waits for its contents, which come within a few hundredths of a second. */
export const PATIENCE = 300;

/** What a look gets as props: the hub, what is drawn in the person's order, and whether the glass is liquid (read once, when the hub was drawn). */
export interface LookProps {
  hub: Hub;
  blocks: Block[];
  liquid: boolean;
}

/**
 * Everything of the Control Hub that is not drawing: the radios and their waiting, the notes, the turn to the page about sound and back, and to the
 * day where that is a tab, the levels, the quick switches, and what the core is asked to read while the hub looks. Written like `Look`: the page
 * makes one and a look only reads it and calls it. What the person chose and what the computer says are read from the shared state when asked, never
 * copied, so that a change shows at once. Only this class and `Sound.svelte` call the bridge: a test fails when a look contains `invoke(`.
 *
 * Four of its methods are for the page to call from effects, since this file has none of its own (`goOn`, `settle`, `arrive`, `syncLoad`).
 */
export class Hub {
  /** The page that was turned to last (`page` is the one that shows). */
  #page = $state<Page>('main');
  /** A page was turned: the one that comes slides in a little. The first one comes with the panel. */
  turned = $state(false);
  /** Something to say under the connections, and where to go about it. */
  note = $state<Note | null>(null);

  /** Once a radio was pressed the connections stay as they are: without Wi-Fi the network of a cable would get a place, and push the others down. */
  #kept = $state.raw<Connection[] | null>(null);
  /** What a press has asked of a radio while that is under way. `done`: it has been switched, and the status says so in a moment. */
  #asks = $state<Record<Radio, { on: boolean; done: boolean } | null>>({ wifi: null, bluetooth: null });
  #settling: Partial<Record<Radio, ReturnType<typeof setTimeout>>> = {};
  /** The turn to the page about sound is waiting for its contents. */
  #opening = $state<ReturnType<typeof setTimeout>>();
  /** The control that opened the page about sound, which the keyboard goes back to. */
  #opener: HTMLElement | null = null;
  /** The core has been asked to read the load. */
  #loading = false;
  /** The number the core gave the panel that this hub is in. */
  #token: number;

  constructor(asked: Asked = { token: 0 }) {
    this.#token = asked.token;
    this.#page = asked.page ?? 'main';
  }

  // What is read -------------------------------------------------------------------------------------

  get status(): SystemStatus {
    return shell.s!.status;
  }

  /** What the person chose: `look`, `modules`, `switches` and `today`. */
  get settings(): Settings['hub'] {
    return shell.s!.settings.hub;
  }

  /** The day is a tab beside the controls, and not a panel of its own. */
  get tabbed(): boolean {
    return this.settings.today === 'tab';
  }

  /** The page that shows: the controls; the day, while it is a tab here; or what sound comes out of and how loud each app is. */
  get page(): Page {
    // The day can have got its own panel again while the hub is open: without the tabs nothing would lead back from it.
    return this.#page === 'today' && !this.tabbed ? 'main' : this.#page;
  }
  set page(to: Page) {
    this.#page = to;
  }

  get dark(): boolean {
    return shell.s!.appearance.theme === 'dark';
  }

  /** What is drawn, in the person's order. */
  get blocks(): Block[] {
    return blocksOf(this.settings.modules, this.status, this.settings.switches);
  }

  /** The network and the radios, as the first press found them. */
  get connections(): Connection[] {
    return this.#kept ?? connectionsOf(this.status);
  }

  /** The quick switches, in the person's order. */
  get quick(): Quick[] {
    return quickOf(this.settings.switches, { dark: this.dark, awake: this.status.awake });
  }

  get readings(): Reading[] {
    return readingsOf(this.status.load);
  }

  /** What a radio has been asked for, until the status agrees or it takes too long. Null when nothing is under way. */
  asked(radio: Radio): boolean | null {
    return this.#asks[radio]?.on ?? null;
  }

  /** The radio is on, or about to be. */
  radioOn(radio: Radio): boolean {
    return this.#asks[radio] ? this.#asks[radio].on : this.status[radio] === 'on';
  }

  // The radios ---------------------------------------------------------------------------------------

  /** Switches a radio, and shows it so at once. Windows takes a second or two; the status then agrees (`settle`), or the place gives up waiting. */
  async flip(radio: Radio): Promise<void> {
    if (this.#asks[radio]) return;
    this.#kept ??= this.connections;
    this.note = null;
    const state = this.status[radio];
    if (state !== 'on' && state !== 'off') {
      this.note = heldNote(radio);
      return;
    }
    const on = state === 'off';
    clearTimeout(this.#settling[radio]);
    this.#asks[radio] = { on, done: false };
    try {
      await bridge().invoke('set_radio', { radio, on });
      this.#asks[radio] = { on, done: true };
      this.#settling[radio] = setTimeout(() => (this.#asks[radio] = null), SETTLE);
    } catch (error) {
      this.#asks[radio] = null;
      this.note = refusedNote(radio, on, error);
    }
  }

  /** Ends the wait on a radio whose status now says what was asked. Called from an effect, so it runs again when the status changes. */
  settle(): void {
    for (const radio of ['wifi', 'bluetooth'] as const) {
      const ask = this.#asks[radio];
      if (ask?.done && this.status[radio] === (ask.on ? 'on' : 'off')) {
        clearTimeout(this.#settling[radio]);
        this.#asks[radio] = null;
      }
    }
  }

  // Quick switches and pages ----------------------------------------------------------------------------

  /** A press on a quick switch. Lock and Show Desktop close the hub first, so that it is gone before they act. */
  press(id: HubSwitch): Promise<void> {
    switch (id) {
      case 'dark':
        return this.act('toggle-theme');
      case 'awake':
        return this.#send('keep_awake', { on: !this.status.awake });
      case 'lock':
        return this.#closeThen('lock');
      case 'desktop':
        return this.#closeThen('show-desktop');
      default:
        // What only opens a page of Windows Settings: nothing documented sets it.
        return this.openPage(id);
    }
  }

  /** Opens the page of Windows Settings that belongs to a place of the hub, or Task Manager for the figures. */
  openPage(id: PageId): Promise<void> {
    if (Object.hasOwn(QUICK_PAGES, id)) return this.#send('open_uri', { uri: QUICK_PAGES[id as HubSwitch] });
    return this.act(ACTIONS[id as keyof typeof ACTIONS]);
  }

  /** One of the core's actions by its name (`run_action`). */
  act(id: string): Promise<void> {
    return this.#send('run_action', { id });
  }

  async #closeThen(action: string): Promise<void> {
    await this.#send('close_panel');
    await this.act(action);
  }

  // Levels and what plays -------------------------------------------------------------------------------

  setBrightness(level: number): void {
    void this.#send('set_brightness', { level });
  }

  setVolume(level: number): void {
    void this.#send('set_volume', { level });
  }

  toggleMute(): void {
    void this.#send('toggle_mute');
  }

  media(action: 'previous' | 'toggle' | 'next'): void {
    void this.#send('media_control', { action });
  }

  // The page about sound -----------------------------------------------------------------------------------

  #turn(to: Page): void {
    clearTimeout(this.#opening);
    this.#opening = undefined;
    this.page = to;
    this.turned = true;
  }

  /** The core reads the outputs and the apps only from now on. The page is turned when they are there: before, it would be short, and grow at once. */
  openSound(): void {
    if (this.#opening !== undefined) return;
    void this.#send('watch_sound', { on: true });
    this.#opening = setTimeout(() => this.#turn('sound'), PATIENCE);
  }

  /** Turns the page about sound as soon as its contents have come. Called from an effect, so it runs again when the status changes. */
  arrive(): void {
    if (this.#opening !== undefined && this.status.sound) untrack(() => this.#turn('sound'));
  }

  async back(): Promise<void> {
    void this.#send('watch_sound', { on: false });
    this.#turn('main');
    await tick();
    this.#opener?.focus({ preventScroll: true });
  }

  /** The control that opens the page about sound says so, so that the keyboard goes back to it: `{@attach hub.opens}`. */
  opens: Attachment<HTMLElement> = (element) => {
    this.#opener = element;
    return () => {
      if (this.#opener === element) this.#opener = null;
    };
  };

  // The day as a tab ---------------------------------------------------------------------------------------

  /**
   * A tab was chosen. Whoever opened the hub is told by way of the core: the button that is lit in the menu bar is the one of the page that shows, and a
   * press on it closes the hub. The readings end or begin with the page (`wantsLoad`).
   */
  show(to: TabPage): void {
    const onTheWay = this.#opening !== undefined;
    if (to === this.page && !onTheWay) return;
    // The page about sound was asked for a moment ago, or shows: nobody looks at what is read for it any more.
    if (onTheWay || this.page === 'sound') void this.#send('watch_sound', { on: false });
    this.#turn(to);
    void this.#send('panel_page', { token: this.#token, page: to });
  }

  /**
   * The core has opened the hub anew while it was on the screen, because the other of its two buttons in the menu bar was pressed. The same hub goes
   * on, on the page that was asked for. What the core read for the one before has ended with that (`closed` in `panels.rs`), so it is asked again for
   * what this page shows. Called from an effect; nothing happens for the panel that the hub is in already.
   */
  goOn(asked: Asked): void {
    if (asked.token === this.#token) return;
    this.#token = asked.token;
    this.#loading = false;
    const to = asked.page ?? 'main';
    if (to !== this.page || this.#opening !== undefined) this.#turn(to);
    this.syncLoad();
  }

  /** The way back by the keyboard. */
  onKey(e: KeyboardEvent): void {
    if (this.page === 'sound' && (e.key === 'Backspace' || (e.key === 'ArrowLeft' && e.altKey))) {
      e.preventDefault();
      void this.back();
    }
  }

  // What the core reads while the hub looks -----------------------------------------------------------------

  /** Whether the page of controls shows the readings, which only then are worth reading. */
  get wantsLoad(): boolean {
    return this.page === 'main' && this.blocks.some((block) => block.parts.includes('readings'));
  }

  /** Asks the core to read the load only while it is wanted, once for each change. Called from an effect. */
  syncLoad(): void {
    const wanted = this.wantsLoad;
    if (wanted === this.#loading) return;
    this.#loading = wanted;
    void this.#send('watch_load', { on: wanted });
  }

  /** Lets go of the timers when the hub goes. */
  stop(): void {
    clearTimeout(this.#opening);
    for (const timer of Object.values(this.#settling)) clearTimeout(timer);
  }

  /** Every call of the core goes through here: one that fails is a line in the log, not an error that nobody sees. */
  #send(command: string, args?: Record<string, unknown>): Promise<void> {
    return bridge()
      .invoke(command, args)
      .catch((error: unknown) => console.warn(command, error));
  }
}
