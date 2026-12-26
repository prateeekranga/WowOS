// The new words of the Control Hub, which its panel and the Settings window both need. This table is part of the common one (`en.ts` spreads
// it in), so what stands here is loaded by every surface: keep it to what both windows say. What only Settings says (the titles and notes of
// the hub's rows) is better in `settings.ts` or in a table of its own for Settings, which only that window loads. The older words of the hub
// are `hub.*` in `en.ts`.

export const hubEn = {
  // The quick switches that are new. Dark Mode and Keep Awake are `hub.darkMode` and `hub.keepAwake` in `en.ts`.
  'hub.lock': 'Lock',
  'hub.showDesktop': 'Show Desktop',
  'hub.nightLight': 'Night Light',
  'hub.doNotDisturb': 'Do Not Disturb',
  'hub.hotspot': 'Mobile Hotspot',

  // What the display's level is, said under its name where a look has room for a second line (Rings).
  'hub.brightness': 'Brightness',

  // Processor and memory. The figures are one button, and it says all of them by name.
  'hub.processor': 'Processor',
  'hub.memory': 'Memory',
  'hub.readingSaid': '{name}, {value} percent',
  'hub.readingNone': '{name}, not read yet',
  'hub.memoryOf': '{used} of {total} GB',
  'hub.opensManager': 'Opens Task Manager',

  // A hub with nothing in it.
  'hub.empty': 'Nothing is shown here yet.',
  'hub.emptyChoose': 'Choose what to show',

  // The tabs of the hub, for a person who has the day as one of them. The other is called `status.today`, as the panel of its own.
  'hub.controls': 'Controls',
  'hub.pages': 'Pages',
  'hub.settings': 'Control Hub Settings…',
} as const;
