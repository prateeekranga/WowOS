// Search is made of sources: the sum, the apps, the windows, the actions, the pages, the settings of WowOS, the files and the web row. Each is read apart, so that
// one that fails does not take the others with it and leave the person with a field and nothing under it.

/** The sources that were said to have failed, so that a fault that comes with every key is said once and not at every one. */
const said = new Set<string>();

/**
 * Reads one source of rows. A source that throws gives `none` (no rows) and nothing else is lost. It is said once to the console, for whoever looks: a person
 * is not told of a fault they can do nothing about, and a list with a row missing is better than none.
 */
export function fromSource<T>(name: string, read: () => T, none: T): T {
  try {
    return read();
  } catch (error) {
    if (!said.has(name)) {
      said.add(name);
      console.warn(`search: "${name}" failed and gives no rows`, error);
    }
    return none;
  }
}
