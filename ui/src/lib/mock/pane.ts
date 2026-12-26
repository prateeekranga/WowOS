import type { Appearance, GlassStep, Pane, Scheme, Settings, StripGlass, SurfaceName, TextColour } from '../types';

// How the stand-in works out the pane of a piece of glass, as the real core does (`Panes` in `crates/wowos-shell/src/model.rs`, `Shared::pane`
// in `src-tauri/src/store.rs`): the text, the kind of glass and its strength. What is open keeps the pane it was opened with, so the callers
// of these keep what they are given.

/** The scheme that the person's choice of text colour makes: light text sits on dark glass. None while the text follows the picture. */
export function chosenScheme(text: TextColour): Scheme | null {
  return text === 'light' ? 'dark' : text === 'dark' ? 'light' : null;
}

/**
 * The strength of one surface: every surface is solid while Windows has transparency off, and otherwise a strip has the step of its own
 * (`bar.glass`, `dock.glass`) unless it says `same`, which is the step of everything else.
 */
export function stepOf(settings: Settings, appearance: Pick<Appearance, 'reduceTransparency'>, own: StripGlass = 'same'): GlassStep {
  if (appearance.reduceTransparency) return 'solid';
  return own === 'same' ? settings.appearance.glass : own;
}

/** The pane of everything that is not the bar or the dock: Search, the panels, the previews and Quick Preview. */
export function restPane(settings: Settings, appearance: Appearance): Pane {
  return {
    scheme: chosenScheme(settings.appearance.text) ?? appearance.theme,
    material: settings.appearance.material,
    step: stepOf(settings, appearance),
  };
}

/**
 * The pane of the menu bar or of the dock. `judged` is the scheme that the picture behind it was judged to have, which its text follows.
 * A strip that is solid has no picture to judge, so its text follows the theme, as the flat colour it draws does.
 */
export function stripPane(settings: Settings, appearance: Appearance, own: StripGlass, judged: Scheme): Pane {
  const step = stepOf(settings, appearance, own);
  return {
    scheme: chosenScheme(settings.appearance.text) ?? (step === 'solid' ? appearance.theme : judged),
    material: settings.appearance.material,
    step,
  };
}

/**
 * The pane of a surface that opens over the desktop. The App Grid and the view of all windows stay exactly as they were, whatever kind and
 * strength of glass is chosen: dark, frosted and standard, which has no limit on it (as `pane_of` in `src-tauri/src/overlays.rs` has it).
 * Only solid reaches them, when everything is solid and there is no picture. Search has the pane of the rest, and so has the App Grid when it is
 * a sheet in a window in the middle.
 */
export function overlayPane(name: SurfaceName, settings: Settings, appearance: Appearance): Pane {
  const rest = restPane(settings, appearance);
  // A grid that stands in a window is a sheet of glass like a panel's: the glass of the rest, and always dark, because its names are white.
  if (name === 'grid' && settings.appGrid.frame === 'window' && rest.step !== 'solid') return { ...rest, scheme: 'dark' };
  return name === 'grid' || name === 'overview' ? { scheme: 'dark', material: 'frosted', step: rest.step === 'solid' ? 'solid' : 'standard' } : rest;
}
