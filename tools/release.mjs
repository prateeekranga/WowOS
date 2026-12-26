#!/usr/bin/env node
// Builds the two programs to be handed out, and makes sure they do not say whose computer built them.
//
//   npm run release                          the interface, then wowos.exe and wowos-guard.exe
//   node tools/release.mjs --check [file..]  builds nothing: only searches the two programs in
//                                            target\release, or the files that are named
//
// Why `cargo build --release` is not enough: the compiler writes the path of a source file into the
// program wherever that file can stop with an error message. The libraries lie in cargo's own folder,
// inside the home folder of whoever builds, so a program built that way contains
// `C:\Users\<name>\.cargo\registry\...` a few hundred times. The compiler can be told to write something
// else in place of a folder (--remap-path-prefix), and this script tells it to.
// Cargo is getting a setting for the same thing (`trim-paths`). Once that is stable, it can go in the
// release profile in Cargo.toml and replace the flags here; the search stays useful.
//
// The flags are part of what cargo knows a build by, so the first run compiles every library again.
//
// Whatever the flags did, the programs are searched for those folders afterwards.
// tools/make-installer.ps1 runs the same search before it packs anything.
//
// Plain Node, no dependencies. `cargo` must be on the PATH (see tools/dev-env.ps1 if you build without
// Microsoft's tools).

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const home = os.homedir();

const PROGRAMS = ['wowos.exe', 'wowos-guard.exe'].map((name) => path.join(root, 'target', 'release', name));

/**
 * The folders whose names must stay out of a program, each with what is written in its place. Of two
 * that fit a path the compiler takes the last, so a folder inside another one comes after it.
 */
const FOLDERS = [
  { folder: home, instead: '/home' },
  { folder: process.env.RUSTUP_HOME || path.join(home, '.rustup'), instead: '/rustup' },
  { folder: process.env.CARGO_HOME || path.join(home, '.cargo'), instead: '/cargo' },
  { folder: root, instead: '/wowos' },
]
  .map(({ folder, instead }) => ({ folder: path.resolve(folder), instead }))
  // A whole drive says nothing about anybody, and its two letters are found in any program.
  .filter(({ folder }) => folder !== path.parse(folder).root);

function die(message, code = 1) {
  console.error(`release: ${message}`);
  process.exit(code);
}

/** The compiler flags this terminal already asks for. Cargo reads them from one place only, the first
 *  of these two that is set, so they have to be passed on together with ours. */
function flagsInUse() {
  const { CARGO_ENCODED_RUSTFLAGS: encoded, RUSTFLAGS: plain } = process.env;
  const flags = encoded !== undefined ? encoded.split('\x1f') : (plain ?? '').split(/\s+/);
  return flags.filter(Boolean);
}

function build() {
  const flags = [...flagsInUse(), ...FOLDERS.map(({ folder, instead }) => `--remap-path-prefix=${folder}=${instead}`)];
  const run = spawnSync(
    'cargo',
    ['build', '--release', '--locked', '-p', 'wowos', '-p', 'wowos-guard', '--features', 'wowos/custom-protocol'],
    { cwd: root, env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') }, stdio: 'inherit' },
  );
  if (run.error) die(`could not run cargo (${run.error.message}); run \`. .\\tools\\dev-env.ps1\` first if you build without Microsoft's tools`);
  if (run.status !== 0) die('cargo did not build the programs; read what it printed above');
}

/**
 * How often a file names one of the folders: [{ folder, times }], empty when it names none. Looks for
 * every way a program may hold a path: either slash, a backslash written twice, 8-bit and 16-bit text,
 * any capitals.
 */
function namedIn(file) {
  // One character for each byte, so that the same search works for both kinds of text.
  const text = fs.readFileSync(file).toString('latin1').toLowerCase();
  const inside = (folder, other) => folder !== other && folder.toLowerCase().startsWith(`${other.toLowerCase()}${path.sep}`);
  const found = [];
  for (const { folder } of FOLDERS) {
    // Finding a folder also finds what lies in it.
    if (FOLDERS.some((other) => inside(folder, other.folder))) continue;
    let times = 0;
    for (const spelling of new Set([folder, folder.replaceAll('\\', '/'), folder.replaceAll('\\', '\\\\')])) {
      for (const encoding of ['utf8', 'utf16le']) {
        const wanted = Buffer.from(spelling, encoding).toString('latin1').toLowerCase();
        times += text.split(wanted).length - 1;
      }
    }
    if (times > 0) found.push({ folder, times });
  }
  return found;
}

const [option, ...files] = process.argv.slice(2);
if (option !== undefined && option !== '--check') {
  die('usage: npm run release, or  node tools/release.mjs --check [file...]', 2);
}
if (option === undefined) build();

const searched = files.length > 0 ? files.map((file) => path.resolve(file)) : PROGRAMS;
let clean = true;
for (const file of searched) {
  const name = path.relative(root, file).startsWith('..') ? file : path.relative(root, file);
  if (!fs.existsSync(file)) die(`${name} is missing`, 2);
  const found = namedIn(file);
  for (const { folder, times } of found) {
    console.log(`${name} contains the name of the folder ${folder} ${times} time${times === 1 ? '' : 's'}`);
  }
  if (found.length > 0) clean = false;
  else console.log(`${name}: ${fs.statSync(file).size} bytes, no folder of this computer named in it`);
}
if (!clean) {
  // On the ordinary output, like the lines above: make-installer.ps1 reads them.
  console.log(option === undefined
    ? 'release: the compiler was told to leave these folders out, and one is still there. Do not hand the program out.'
    : 'release: build with  npm run release  before you hand this out.');
  process.exit(1);
}
