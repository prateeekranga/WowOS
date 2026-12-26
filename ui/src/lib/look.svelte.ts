import { bridge } from './bridge';
import { t } from './strings';

/**
 * Quick Preview of a file in a list that this page has: what Search has found, or the newest files of Downloads. The core shows it
 * (`src-tauri/src/quick.rs`), and the page keeps the keyboard. So it is the page's keys that go from file to file and put the preview away.
 */
export class Look {
  /** The file that is shown, by its list and its place in that. */
  #file = $state.raw<{ set: number; row: number } | null>(null);
  /** The name of the file that it was opened for. */
  #name = $state('');
  /** The number of what was asked for last. */
  #ask = 0;

  get open(): boolean {
    return this.#file !== null;
  }

  /**
   * What the page's status line says for a screen reader: that a preview has opened. Its window does not have the keyboard, and nothing
   * is said of it. The files after that are named by the page, whose list the person goes along.
   */
  get said(): string {
    return this.open ? t('quick.label', { name: this.#name }) : '';
  }

  start(name: string, set: number, row: number): void {
    this.#name = name;
    this.follow(set, row);
  }

  /** Goes on to this file, if it is another one. */
  follow(set: number, row: number): void {
    if (this.#file?.set === set && this.#file.row === row) return;
    this.#file = { set, row };
    this.#send({ set, row });
  }

  close(): void {
    if (!this.open) return;
    this.#file = null;
    this.#send({});
  }

  /** Listens for the end of the preview, which can come from elsewhere: a click on its own buttons, or a display that is unplugged. */
  connect(): Promise<() => void> {
    return bridge().listen<unknown>('quick://closed', (ask) => this.#gone(ask));
  }

  #send(file: { set?: number; row?: number }): void {
    const ask = ++this.#ask;
    bridge()
      .invoke('preview_file', { ...file, ask })
      .catch((error: unknown) => {
        // The core does not have this list any more.
        console.warn('preview_file', error);
        this.#gone(ask);
      });
  }

  /** What is said of a preview that something else was asked for since is out of date. */
  #gone(ask: unknown): void {
    if (ask === this.#ask) this.#file = null;
  }
}
