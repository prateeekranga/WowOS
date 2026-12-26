<script lang="ts" module>
  import { barShapes } from './shapes/bar';
  import { hubShapes } from './shapes/hub';
  import { line } from './shapes/line';

  // Small monochrome symbols drawn for this project. Each is designed on a 16 x 16 grid and inherits the text colour.
  // The ones that belong to one area of the program stand in that area's own file below `shapes/`, and are joined here.
  const common = {
    // The WowOS mark: an arched window with a mullion and a transom.
    logo: `<path ${line} stroke-width="1.5" d="M3.6 14V7.2a4.4 4.4 0 0 1 8.8 0V14z"/><path ${line} stroke-width="1.2" d="M8 2.9V14M3.6 8.6h8.8"/>`,
    search: `<circle ${line} stroke-width="1.5" cx="7" cy="7" r="4.2"/><path ${line} stroke-width="1.5" d="M10.2 10.2 13.5 13.5"/>`,
    // The Control Hub: three upright faders, each set to another height. (Not two switches one above the other: that is another maker's sign.)
    hub: `<path ${line} d="M3.5 3v10M8 3v10M12.5 3v10"/><circle cx="3.5" cy="10" r="2" fill="currentColor"/><circle cx="8" cy="5.6" r="2" fill="currentColor"/><circle cx="12.5" cy="8.4" r="2" fill="currentColor"/>`,
    // The App Grid: nine apps.
    grid: `<path ${line} stroke-width="2.7" d="M3.6 3.6h.01M8 3.6h.01M12.4 3.6h.01M3.6 8h.01M8 8h.01M12.4 8h.01M3.6 12.4h.01M8 12.4h.01M12.4 12.4h.01"/>`,
    // All Windows: one window behind another.
    windows: `<rect ${line} x="1.9" y="5.9" width="9" height="7.4" rx="1.6"/><path ${line} d="M4.9 3.9a1.5 1.5 0 0 1 1.4-1.2h6a1.8 1.8 0 0 1 1.8 1.8v4.6a1.5 1.5 0 0 1-1.2 1.4"/>`,
    wifi: `<path ${line} stroke-width="1.5" d="M5.4 10.3a3.7 3.7 0 0 1 5.2 0M3.3 8a6.7 6.7 0 0 1 9.4 0M1.3 5.7a9.6 9.6 0 0 1 13.4 0"/><circle cx="8" cy="12.6" r="1.15" fill="currentColor"/>`,
    // For Bluetooth, whose own sign is a trademark: a mouse without a cord.
    wireless: `<rect ${line} x="1.9" y="6" width="6" height="8.5" rx="3"/><path ${line} d="M4.9 8.2v1.3M7.8 3.9a4.2 4.2 0 0 1 2.9 2.9M8.5 1.3a7 7 0 0 1 4.9 4.9"/>`,
    ethernet: `<rect ${line} x="2.5" y="3" width="11" height="7.5" rx="1.6"/><path ${line} d="M5.5 13.2h5M8 10.6v2.6"/>`,
    offline: `<circle ${line} cx="8" cy="8" r="5.6"/><path ${line} d="M4.1 4.1l7.8 7.8"/>`,
    check: `<path ${line} stroke-width="1.7" d="M3.4 8.4l3 3 6.2-6.6"/>`,
    chevron: `<path ${line} stroke-width="1.6" d="M6 3.5 10.5 8 6 12.5"/>`,
    bolt: `<path fill="currentColor" d="M9.2 1.5 3.6 9h3.6l-1 5.5L11.9 7H8.3z"/>`,
    shield: `<path ${line} d="M8 2 3 4v3.6c0 3 2 5.3 5 6.4 3-1.1 5-3.4 5-6.4V4z"/>`,
    moon: `<path fill="currentColor" d="M13.4 9.9A5.9 5.9 0 0 1 6.1 2.6a.5.5 0 0 0-.7-.6 6.4 6.4 0 1 0 8.6 8.6.5.5 0 0 0-.6-.7z"/>`,
    sun: `<circle cx="8" cy="8" r="2.9" fill="currentColor"/><path ${line} d="M8 1.6v1.5M8 12.9v1.5M1.6 8h1.5M12.9 8h1.5M3.5 3.5l1 1M11.5 11.5l1 1M12.5 3.5l-1 1M4.5 11.5l-1 1"/>`,
    cup: `<path ${line} d="M2.7 6.5h8.5v3.7a3.2 3.2 0 0 1-3.2 3.2H5.9a3.2 3.2 0 0 1-3.2-3.2zM11.2 7.4h.9a1.75 1.75 0 0 1 0 3.5h-1M5.4 2.4v1.7M8.5 2.4v1.7"/>`,
    speakers: `<rect ${line} x="3.9" y="1.7" width="8.2" height="12.6" rx="1.9"/><circle ${line} cx="8" cy="9.9" r="2.1"/><circle cx="8" cy="5" r="1" fill="currentColor"/>`,
    headphones: `<path ${line} d="M3 9.6V8a5 5 0 0 1 10 0v1.6"/><rect x="2" y="8.8" width="2.9" height="4.7" rx="1.3" fill="currentColor"/><rect x="11.1" y="8.8" width="2.9" height="4.7" rx="1.3" fill="currentColor"/>`,
    screen: `<rect ${line} x="1.7" y="2.7" width="12.6" height="8.2" rx="1.6"/><path ${line} d="M5.4 13.4h5.2"/>`,
    sound: `<path d="M2 6.1h2.3L7.6 3.2v9.6L4.3 9.9H2z" fill="currentColor" stroke="currentColor" stroke-linejoin="round"/><path ${line} d="M10 6a2.8 2.8 0 0 1 0 4M12.2 4a5.6 5.6 0 0 1 0 8"/>`,
    play: `<path fill="currentColor" d="M4.6 2.9a.7.7 0 0 1 1.1-.6l7 5.1a.7.7 0 0 1 0 1.2l-7 5.1a.7.7 0 0 1-1.1-.6z"/>`,
    pause: `<rect x="3.6" y="2.6" width="3.2" height="10.8" rx="1" fill="currentColor"/><rect x="9.2" y="2.6" width="3.2" height="10.8" rx="1" fill="currentColor"/>`,
    next: `<path fill="currentColor" d="M2.2 3.6a.6.6 0 0 1 .95-.5L8 6.6V3.6a.6.6 0 0 1 .95-.5l5.5 4.4a.6.6 0 0 1 0 1L8.95 12.9a.6.6 0 0 1-.95-.5V9.4l-4.85 3.5a.6.6 0 0 1-.95-.5z"/>`,
    previous: `<path fill="currentColor" d="M13.8 3.6a.6.6 0 0 0-.95-.5L8 6.6V3.6a.6.6 0 0 0-.95-.5L1.55 7.5a.6.6 0 0 0 0 1l5.5 4.4a.6.6 0 0 0 .95-.5V9.4l4.85 3.5a.6.6 0 0 0 .95-.5z"/>`,
    back: `<path ${line} stroke-width="1.6" d="M10 3.5 5.5 8l4.5 4.5"/>`,
    globe: `<circle ${line} cx="8" cy="8" r="5.8"/><path ${line} d="M2.2 8h11.6M8 2.2c-2.6 2.9-2.6 8.7 0 11.6M8 2.2c2.6 2.9 2.6 8.7 0 11.6"/>`,
    gear: `<circle ${line} cx="8" cy="8" r="2.1"/><circle ${line} cx="8" cy="8" r="5.3" stroke-dasharray="2.3 1.86" stroke-width="1.9"/>`,
    corners: `<path ${line} d="M2.2 5.6V4.4a2.2 2.2 0 0 1 2.2-2.2h1.2M10.4 2.2h1.2a2.2 2.2 0 0 1 2.2 2.2v1.2M13.8 10.4v1.2a2.2 2.2 0 0 1-2.2 2.2h-1.2M5.6 13.8H4.4a2.2 2.2 0 0 1-2.2-2.2v-1.2"/>`,
    eye: `<path ${line} d="M1.6 8C3.1 5.2 5.4 3.8 8 3.8s4.9 1.4 6.4 4.2c-1.5 2.8-3.8 4.2-6.4 4.2S3.1 10.8 1.6 8z"/><circle cx="8" cy="8" r="2" fill="currentColor"/>`,
    equals: `<path ${line} stroke-width="1.6" d="M3.5 6h9M3.5 10h9"/>`,
    // A display with its menu bar: the strip along the top is the part that is filled.
    bar: `<rect ${line} x="1.8" y="2.9" width="12.4" height="10.2" rx="1.9"/><path fill="currentColor" d="M2.6 6.3h10.8V4.9a1.1 1.1 0 0 0-1.1-1.1H3.7a1.1 1.1 0 0 0-1.1 1.1z"/>`,
    // A picture in a frame: a sun and two hills.
    picture: `<rect ${line} x="1.8" y="2.8" width="12.4" height="10.4" rx="1.9"/><circle cx="5.5" cy="6.1" r="1.15" fill="currentColor"/><path ${line} d="M2.2 12.2l3.9-3.5 2.5 2.2 1.9-1.7 3.3 3"/>`,
  } as const;
  const shapes = { ...common, ...hubShapes, ...barShapes };

  export type GlyphName = keyof typeof shapes;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: GlyphName; size?: number } = $props();
</script>

<svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true">
  {@html shapes[name]}
</svg>

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
