// Adds what only the Settings window says to the table `t` reads. The window imports this before it draws anything (`lib/settings/places.ts`
// does, which every part needs), so a surface that never opens Settings never carries these words.

import { appearanceEn } from './en/appearance';
import { barEn } from './en/bar';
import { dockEn } from './en/dock';
import { gridEn } from './en/grid';
import { searchEn } from './en/search';
import { settingsEn } from './en/settings';
import { stylesEn } from './en/styles';
import { wallpaperEn } from './en/wallpaper';
import { addStrings } from './index';

/** Every key of the eight tables, with its text. */
export const settingsStrings: Readonly<Record<string, string>> = {
  ...settingsEn,
  ...appearanceEn,
  ...wallpaperEn,
  ...dockEn,
  ...barEn,
  ...gridEn,
  ...searchEn,
  ...stylesEn,
};

addStrings(settingsStrings);
