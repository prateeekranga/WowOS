// What the glass needs from the page, in one place, so that the sums and the bookkeeping of the lenses can be tested without a browser: a way to make
// elements of an SVG filter, a place for them to live, a way to turn the pixels of a picture into something an element can show, and a way to know
// that such a picture has been decoded. Everything else of the library asks these four and nothing else.

/** The part of an element that the library uses. */
export interface Node {
  setAttribute(name: string, value: string): void;
  append(...nodes: Node[]): void;
  remove(): void;
}

export interface Page {
  /** An element of an SVG filter, with its attributes (numbers are written as they are) and its children. */
  make(name: string, attributes: Record<string, string | number>, ...children: Node[]): Node;
  /** The one hidden element in which all filters live. Made when first asked for and again if the page took it away. */
  stock(): Node;
  /** A PNG picture of RGBA pixels, as a `data:` address that an element or a filter can show. */
  picture(pixels: Uint8ClampedArray, width: number, height: number): string;
  /**
   * Resolves when a picture from `picture` is decoded and can be drawn without waiting. Never rejects: a picture that cannot be decoded is just not
   * waited for.
   */
  decode(url: string): Promise<void>;
}

const NS = 'http://www.w3.org/2000/svg';

/** The page in a browser. */
export function browserPage(): Page {
  let stock: SVGSVGElement | null = null;
  return {
    make(name, attributes, ...children) {
      const node = document.createElementNS(NS, name);
      for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, String(value));
      node.append(...(children as unknown as globalThis.Node[]));
      return node as unknown as Node;
    },
    stock() {
      if (!stock?.isConnected) {
        stock = document.createElementNS(NS, 'svg');
        stock.setAttribute('width', '0');
        stock.setAttribute('height', '0');
        stock.setAttribute('aria-hidden', 'true');
        stock.setAttribute('data-lenses', '');
        stock.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
        (document.body ?? document.documentElement).append(stock);
      }
      return stock as unknown as Node;
    },
    picture(pixels, width, height) {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext('2d');
      if (!context) return '';
      context.putImageData(new ImageData(pixels as Uint8ClampedArray<ArrayBuffer>, width, height), 0, 0);
      return canvas.toDataURL('image/png');
    },
    async decode(url) {
      try {
        const image = new Image();
        image.src = url;
        await image.decode();
      } catch {
        // A picture that cannot be decoded is drawn as nothing, which is also what waiting for it would have come to.
      }
    },
  };
}

let current: Page | null = null;

/** The page the library draws on: the browser's, unless a test has put in another. */
export function page(): Page {
  return (current ??= browserPage());
}

/** For tests: draw on another page (null: the browser's again). */
export function usePage(other: Page | null): void {
  current = other;
}
