// Reads the source of components for the tests that pin a promise by what a file says: there is no screen in a test, and some promises are
// about what a stylesheet or a piece of markup holds. Nothing in a surface imports this (it reads files).
//
//   const switchCss = component('lib/ui/Switch.svelte').forced;
//
// A file that is not there is an error that names it, so that a test which reads a file that moved fails and does not pass by checking nothing.

import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { withoutComments } from '../tokens';

/** `ui/src`, with a closing slash. */
const root = fileURLToPath(new URL('../../', import.meta.url));

/** One `.svelte` file, in the parts a promise is about. */
export class Component {
  readonly path: string;
  readonly text: string;

  constructor(path: string) {
    this.path = path;
    this.text = readFileSync(`${root}${path}`, 'utf8');
  }

  /** The first script of the component. */
  get script(): string {
    return /<script[^>]*>([\s\S]*?)<\/script>/.exec(this.text)?.[1] ?? '';
  }

  /** The stylesheet, without its comments. */
  get style(): string {
    return withoutComments(/<style>([\s\S]*)<\/style>/.exec(this.text)?.[1] ?? '');
  }

  /** What is drawn: the file without its script, its style and its comments. */
  get markup(): string {
    return this.text
      .replace(/<script[^>]*>[\s\S]*?<\/script>/g, '')
      .replace(/<style>[\s\S]*<\/style>/, '')
      .replace(/<!--[\s\S]*?-->/g, '');
  }

  /** The rules inside the forced-colors media blocks of the stylesheet, as one text (empty when there is none). */
  get forced(): string {
    const css = this.style;
    return [...css.matchAll(/@media \(forced-colors: active\)[^{]*\{/g)]
      .map((m) => {
        // Walk to the brace that closes the media block.
        let depth = 1;
        let i = m.index + m[0].length;
        for (; i < css.length && depth > 0; i++) depth += css[i] === '{' ? 1 : css[i] === '}' ? -1 : 0;
        return css.slice(m.index + m[0].length, i - 1);
      })
      .join('\n');
  }
}

/** The component at `path`, which is relative to `ui/src`: `component('lib/ui/Switch.svelte')`. */
export function component(path: string): Component {
  return new Component(path);
}

/** The text of any file below `ui/src`, for a test that reads something that is no component. */
export function sourceOf(path: string): string {
  return readFileSync(`${root}${path}`, 'utf8');
}

/** Every `.svelte` file below the folder `dir` of `ui/src`, as paths relative to `ui/src` with forward slashes, in name order. */
export function svelteFilesBelow(dir: string): string[] {
  return readdirSync(`${root}${dir}`, { recursive: true, encoding: 'utf8' })
    .filter((name) => name.endsWith('.svelte'))
    .map((name) => `${dir}/${name.replaceAll('\\', '/')}`)
    .sort();
}

/** Every `.ts` and `.svelte` file below the folder `dir`, not counting tests, in the same form. */
export function codeFilesBelow(dir: string): string[] {
  return readdirSync(`${root}${dir}`, { recursive: true, encoding: 'utf8' })
    .filter((name) => /\.(ts|svelte)$/.test(name) && !/\.test\.ts$/.test(name))
    .map((name) => `${dir}/${name.replaceAll('\\', '/')}`)
    .sort();
}
