#!/usr/bin/env node
// Writes THIRD-PARTY-LICENSES.txt: every open-source component that ends up in the Windows program,
// with its licence expression, where it comes from, and the licence and notice texts found in its
// own package. Those texts have to travel with the binaries (MIT, BSD and Apache-2.0 all say so),
// and this is the file the installer ships beside the program.
//
//   node tools/licences.mjs [--out <file>] [--target <triple>] [--metadata <file>] [--loader <dll|none>] [--check]
//
// Where the list comes from, and why that is the truth and not a guess:
//
//   Rust crates   `cargo metadata` for the platform being built. We start at the two programs
//                 (`wowos`, `wowos-guard`) and follow only normal dependencies. Build-only and
//                 dev-only crates are not followed, and neither is anything behind a procedural
//                 macro: those run inside the compiler and none of their code reaches the program.
//   npm packages  Vite bundles whatever the interface sources import. We read the imports in
//                 ui/src, then follow the import statements inside each package from the files
//                 that were imported (through its `exports` map), so the compiler half of Svelte,
//                 which only runs at build time, is not listed but its runtime is. The packages
//                 are looked up in package-lock.json and read from node_modules. Vite itself is
//                 listed as well, for the few helper lines it writes into every bundle (NPM_EXTRA).
//   Other parts   Code that is in the program or the installer without being a package of either
//                 kind, each one keyed to something that changes when the code does:
//                   - Microsoft's WebView2 loader, from the webview2-com-sys crate: linked into
//                     wowos.exe by builds with Microsoft's tools, shipped as WebView2Loader.dll
//                     beside it by builds for the gnu targets (LOADERS);
//                   - the Rust standard library, statically linked into every build: its notices
//                     are the Rust project's own COPYRIGHT-library.html, read from the toolchain
//                     that runs this tool;
//                   - for the gnullvm target (llvm-mingw), the mingw-w64 runtime that is statically
//                     linked in (MINGW_RUNTIME), with its text kept in src-tauri/installer/notices.
//                     The plain gnu target (GCC's runtime) links other code and has not been looked
//                     at: it is a failure, not a guess;
//                   - what the installer itself embeds from the Tauri bundler (INSTALLER_PARTS).
//
// It fails, naming the component and exiting with 1, on a licence it does not recognise, a licence
// whose text is not in the package, a licence-like file deeper in a package that nobody has looked
// at (NESTED_TEXTS), a package that declares no licence, and copyleft terms (GPL, AGPL, LGPL and
// friends) that matter for a program handed out as a binary. Weak, file-level terms such as MPL-2.0
// are not a failure once a person has accepted them (ACCEPTED_REVIEW); they get a section of their
// own for a person to read. With --check, a weak-terms licence that nobody has accepted fails too.
// Nothing is written when anything failed.
//
// The output does not depend on the machine's language or on how git wrote the line endings: every
// ordering is by code unit, and the two lock files are hashed with their line ends made uniform.
//
// Plain Node, no dependencies. `cargo` and `rustc` must be on the PATH (see tools/dev-env.ps1 if you
// build without Microsoft's tools); `--metadata <file>` reuses a saved `cargo metadata` output instead.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

// ---------------------------------------------------------------------------------------------
// Settings that are decisions, not discoveries

/** The two programs in the installer. Everything is found by walking down from these. */
const ROOT_CRATES = ['wowos', 'wowos-guard'];

/** Licences that may be handed out in a binary with only the notice. */
const PERMISSIVE = new Set([
  'MIT', 'MIT-0', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', '0BSD', 'Unlicense', 'CC0-1.0',
  'BSL-1.0', 'Unicode-3.0', 'Unicode-DFS-2016', 'CDLA-Permissive-2.0',
]);
/** An exception makes a licence more permissive only when it is known to. Anything else is unrecognised. */
const PERMISSIVE_WITH = new Set(['Apache-2.0 WITH LLVM-exception']);
/**
 * Terms that apply to the files they cover and not to the whole program. A person looks at each
 * one, and it only passes `--check` once it is in ACCEPTED_REVIEW. Anything that is not an SPDX
 * identifier (LicenseRef-...) is not in here on purpose: it is unrecognised, and so a failure.
 * OpenSSL (an advertising clause) and CC-BY-4.0 are not in here either, for the same reason.
 */
const REVIEW = new Set(['MPL-2.0', 'MPL-1.1', 'EPL-1.0', 'EPL-2.0', 'CDDL-1.0', 'CDDL-1.1']);
/**
 * The weak-terms licences (and the few special notices below) that this tool lets through. Each says
 * why, and shows up in the list's second section whether accepted or not. The entries so far were made
 * on a first reading while the tool was written; they are the owner's decision to confirm or change.
 */
const ACCEPTED_REVIEW = {
  'MPL-2.0': 'terms that apply to the MPL-covered files only; the text and the source address of each version are in the list',
  'LicenseRef-Microsoft-WebView2-SDK': 'Microsoft\'s notice for the WebView2 loader, in the wording of the three-clause BSD licence',
  'LicenseRef-MinGW-w64-runtime': 'the notices the mingw-w64 runtime asks for when it is linked in statically, kept whole',
};
/** Terms that reach the whole program once it is handed out as a binary. Always a failure. */
const COPYLEFT = /GPL|SSPL|EUPL|OSL-|CPAL|RPL-/i;

/** Where a component offers a choice (A OR B) and every option is fine, the earlier one is the one we count. */
const PREFERENCE = ['MIT', 'MIT-0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', 'Apache-2.0', '0BSD', 'CC0-1.0', 'Unlicense'];

/**
 * A phrase that is in the text of a licence and nowhere else, so that "this package says MIT" can be
 * checked against "this package contains the text of the MIT licence".
 */
const TEXT_MARKER = {
  'MIT': /Permission is hereby granted, free of charge/i,
  'MIT-0': /Permission is hereby granted, free of charge/i,
  'Apache-2.0': /Apache License[\s\S]*Version 2\.0/i,
  'BSD-2-Clause': /Redistribution\s+and\s+use\s+in\s+source\s+and\s+binary\s+forms[\s\S]*Redistributions\s+in\s+binary\s+form\s+must\s+reproduce/i,
  'BSD-3-Clause': /Redistribution\s+and\s+use\s+in\s+source\s+and\s+binary\s+forms[\s\S]*Redistributions\s+in\s+binary\s+form\s+must\s+reproduce[\s\S]*(Neither\s+the\s+name|The\s+name\s+of\s+the\s+author\s+may\s+not|may\s+be\s+used\s+to\s+endorse\s+or\s+promote)/i,
  'ISC': /Permission to use, copy, modify, and\/or distribute/i,
  '0BSD': /Permission to use, copy, modify, and\/or distribute/i,
  'Zlib': /This software is provided 'as-is'|zlib licen[cs]e/i,
  'Unlicense': /free and unencumbered software/i,
  'CC0-1.0': /CC0|Creative Commons Zero/i,
  'BSL-1.0': /Boost Software License/i,
  'Unicode-3.0': /UNICODE LICENSE V3/i,
  'Unicode-DFS-2016': /UNICODE, INC\. LICENSE AGREEMENT/i,
  'MPL-2.0': /Mozilla Public License/i,
  'MPL-1.1': /Mozilla Public License/i,
  'EPL-1.0': /Eclipse Public License/i,
  'EPL-2.0': /Eclipse Public License/i,
  'CDDL-1.0': /COMMON DEVELOPMENT AND DISTRIBUTION LICENSE/i,
  'CDDL-1.1': /COMMON DEVELOPMENT AND DISTRIBUTION LICENSE/i,
  'CDLA-Permissive-2.0': /Community Data License Agreement/i,
};

/**
 * Crates that declare no usable licence expression, with the reason we are sure of the answer. Keep it
 * empty if you can. The key is name@version, so a new version asks for a fresh look, and an entry is
 * used only for a crate that declares no expression at all (it never replaces one that is declared).
 */
const CRATE_OVERRIDES = {
  // 'name@1.2.3': { license: 'MIT', why: 'the repository says ...' },
};

/**
 * Licence-like files found below the top of a package folder (src/unicode_tables/LICENSE-UNICODE and
 * the like) whose text is not the text of a file at the top. A person has looked at each package
 * version named here and decided whether the file applies to code that is linked in (carry: true puts
 * the text in the list) or not (carry: false). Any other such file is a failure. Key: name@version.
 */
const NESTED_TEXTS = {
  'regex-syntax@0.8.12': {
    carry: true,
    why: 'the Unicode data licence for the crate\'s tables, which the crate says are under it. Whether the tables are linked into today\'s wowos.exe is not shown, so the text is carried (the safe side).',
  },
};

/**
 * Crates whose published package contains no licence text at all. A person found the text where the
 * crate says its source lives, and it is used here for that one version only: the key is
 * name@version, so a new version asks for a fresh look. `file` is a text kept in the repository;
 * `borrow` is another crate in the same list whose package has the text.
 */
const SUPPLIED_TEXTS = {
  'webview2-com@0.39.1': { file: 'src-tauri/installer/notices/webview2-rs.txt', from: 'the LICENSE file of https://github.com/wravery/webview2-rs, which the crate names as its repository (main branch, read on 2026-12-24)' },
  'webview2-com-sys@0.39.1': { file: 'src-tauri/installer/notices/webview2-rs.txt', from: 'the LICENSE file of https://github.com/wravery/webview2-rs, which the crate names as its repository (main branch, read on 2026-12-24)' },
  'alloc-stdlib@0.3.0': { borrow: 'alloc-no-stdlib@3.0.0', from: 'the LICENSE file of alloc-no-stdlib, the sister crate published from the same repository (https://github.com/dropbox/rust-alloc-no-stdlib)' },
  'selectors@0.41.0': { borrow: 'cssparser@0.38.0', from: 'the MPL-2.0 text that cssparser ships; the licence text is the same for every project that uses it' },
};

/**
 * Microsoft's WebView2 loader. The webview2-com-sys crate carries it (x64/WebView2Loader.dll and
 * x64/WebView2LoaderStatic.lib, from the `Microsoft.Web.WebView2` NuGet package), and Microsoft's code
 * is in what is handed out either way: builds with Microsoft's tools link the static library into
 * wowos.exe, builds for the gnu targets load the DLL and ship it beside wowos.exe. So the entry is
 * always listed, and it is keyed to the crate and its version (a new version carries a new SDK and
 * asks for a fresh look), not to a file that may or may not be on disk. Both files are compared with
 * their SHA-256. `notice` is the package's LICENSE.txt, kept in the repository.
 */
const LOADERS = {
  'webview2-com-sys@0.39.1': {
    sdk: '1.0.3800.47',
    dllSha256: '86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5',
    libSha256: '89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8',
    license: 'LicenseRef-Microsoft-WebView2-SDK',
    source: 'https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47 (carried by the webview2-com-sys crate)',
    notice: 'src-tauri/installer/notices/WebView2Loader.txt',
  },
};

/**
 * The mingw-w64 runtime (start-up code, math and string helpers) that the gnullvm toolchain (llvm-mingw)
 * links into every program statically. Its own file says that some parts need their notices to travel
 * with the binary, so the whole text travels. The texts are kept in src-tauri/installer/notices, and
 * their SHA-256 (of the text with line ends made uniform) is pinned here: CI and other machines do not
 * have the toolchain, and a new llvm-mingw release must be read before it is used. When the toolchain
 * folder (.toolchain/llvm-mingw-*) is present, its copies are compared with ours.
 * `legacy` is the University of Illinois/NCSA block that llvm-mingw's LICENSE.TXT keeps for runtime
 * files that were not relicensed. What else a gnullvm build has inside it needs nothing: LLVM's libunwind
 * and compiler-rt are linked in, but are Apache-2.0 WITH LLVM-exception, which waives the notice
 * conditions for object code; winpthreads and libc++ are not linked in at all. That was read from the
 * built programs of the gnullvm target (no winpthread and no mingw DLL among their imports, libunwind's
 * messages among their strings). It is not known for the plain gnu target, whose Rust toolchain brings
 * GCC's runtime instead (libgcc, libgcc_eh, winpthreads and libstdc++ are in its self-contained folder):
 * that target is refused (see the end of this file) until someone has looked at what it links.
 * (Rust's own rust-mingw component carries copies of the same runtime, and it is not known which copies
 * the link takes; both are the mingw-w64 runtime, so the notice is the same.)
 * The kept runtime file is the toolchain's, byte for byte: its own SHA-256 is
 * 1db8da07b436c68833c0673ffee3d9fcb2526047f3820b81661865dfedc79a1f. The pin below is of the text with
 * line ends made uniform, so a checkout that changed them still matches.
 */
const MINGW_RUNTIME = {
  release: 'llvm-mingw 20261215',
  runtime: {
    file: 'src-tauri/installer/notices/mingw-w64-runtime.txt',
    sha256: '599740f3f04929d647d478162c84cb3633ad3f0721a2c92761b9f5010c3c1ba8',
    inToolchain: 'x86_64-w64-mingw32/share/mingw32/COPYING.MinGW-w64-runtime.txt',
  },
  legacy: {
    file: 'src-tauri/installer/notices/llvm-legacy-uiuc.txt',
    sha256: '32c3a2026e6987b4b5f768ae181c5fb84b658408cee21f857db6be5096d6e358',
    inToolchain: 'LICENSE.TXT', // from the line "Legacy LLVM License" (and the rule above it) to the end
  },
};

/**
 * What the installer itself contains, apart from our program: it comes from the Tauri bundler, which
 * downloads a fixed NSIS toolset the first time it runs. `cli` is the @tauri-apps/cli version this was
 * looked at with; another version may embed other plug-ins, so it is a failure until someone looks.
 * Embedded for certain: nsis_tauri_utils (the log of makensis shows its DLL being written into the
 * installer, for the installer and again for the uninstaller). The NSIS stub is zlib/libpng, and the
 * LZMA compression module is CPL-1.0, which is not a notice this list can carry: see docs/ASSETS.md.
 */
const INSTALLER_PARTS = {
  cli: '2.13.1',
  parts: [
    {
      name: 'nsis_tauri_utils',
      version: '0.6.1',
      license: 'MIT OR Apache-2.0',
      source: 'https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.6.1/nsis_tauri_utils.zip',
      repository: 'https://github.com/tauri-apps/nsis-tauri-utils',
      file: 'src-tauri/installer/notices/nsis_tauri_utils-MIT.txt',
      sha256: 'db6ab7da99a2c492c6f2dd5d529a98b77cca0b7bb1ae973d450d0bc783306333',
      why: 'a plug-in the Tauri bundler embeds in WowOS\'s installer (the setup file only, never in the program); the same plug-in is used again by the uninstaller. Also offered under Apache-2.0.',
    },
  ],
};

/**
 * Packages that are in the built interface without being imported by name. Vite writes its
 * modulepreload polyfill and its preload helper into every bundle, so its MIT notice has to travel.
 * Keyed by the installed version (another one is a failure until someone looks). Only the part of the
 * licence file before `until` is taken: the rest of vite's LICENSE.md is 100 KB of texts for code that
 * the published vite contains and the bundle does not.
 */
const NPM_EXTRA = {
  vite: {
    version: '8.4.5',
    file: 'LICENSE.md',
    until: '# Licenses of bundled dependencies',
    why: 'bundler helper code that vite writes into the built interface (the modulepreload polyfill and the preload helper); vite itself is a devDependency',
  },
};

// ---------------------------------------------------------------------------------------------
// Command line

function parseArgs(argv) {
  const options = { out: path.join(root, 'THIRD-PARTY-LICENSES.txt'), target: null, metadata: null, loader: undefined, check: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) usage(`${arg} needs a value`);
      return argv[++i];
    };
    if (arg === '--out') options.out = path.resolve(value());
    else if (arg === '--target') options.target = value();
    else if (arg === '--metadata') options.metadata = path.resolve(value());
    else if (arg === '--loader') options.loader = value();
    else if (arg === '--check') options.check = true;
    else if (arg === '-h' || arg === '--help') usage();
    else usage(`unknown argument ${arg}`);
  }
  return options;
}

function usage(error) {
  const text = `Usage: node tools/licences.mjs [options]

  --out <file>        where to write the list (default: THIRD-PARTY-LICENSES.txt in the repository root)
  --target <triple>   the Rust target to list for (default: the one rustc builds for)
  --metadata <file>   read this saved \`cargo metadata --format-version 1\` output instead of running cargo
  --loader <dll|none> the WebView2Loader.dll that will ship beside wowos.exe. Builds for the gnu targets
                      need one (default: target/release/WebView2Loader.dll, and \`none\` is refused);
                      builds with Microsoft's tools link the loader in, so no file is needed
  --check             do everything except write the file; also fails on weak-terms licences
                      (MPL and the like) that nobody has accepted yet

Exit code 0: the list is complete. 1: a component has a problem (nothing is written). 2: could not run.`;
  if (error) {
    console.error(`licences: ${error}\n\n${text}`);
    process.exit(2);
  }
  console.log(text);
  process.exit(0);
}

function die(message) {
  console.error(`licences: ${message}`);
  process.exit(2);
}

// ---------------------------------------------------------------------------------------------
// Ordering that does not depend on the machine: plain comparison by code unit, never localeCompare,
// whose answer changes with the language of the system and the version of its collation tables.

const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/** 1.10.0 after 1.9.0: numbers by value, anything else by code unit. */
function compareVersions(a, b) {
  const pa = a.split(/[.+-]/);
  const pb = b.split(/[.+-]/);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] ?? '';
    const y = pb[i] ?? '';
    if (x === y) continue;
    if (/^\d+$/.test(x) && /^\d+$/.test(y)) return Number(x) - Number(y) || cmp(x, y);
    return cmp(x, y);
  }
  return 0;
}

/** Messages that are not failures but that a person running the tool should see. */
const warnings = [];
function warn(message) {
  warnings.push(message);
}

// ---------------------------------------------------------------------------------------------
// Licence expressions (SPDX): "MIT OR Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0", the old "MIT/Apache-2.0"

function parseExpression(text) {
  const tokens = text.replace(/\s*\/\s*/g, ' OR ').match(/\(|\)|[^\s()]+/g) ?? [];
  let at = 0;
  const isWord = (token, word) => token !== undefined && token.toUpperCase() === word;

  function parseOr() {
    const kids = [parseAnd()];
    while (isWord(tokens[at], 'OR')) {
      at++;
      kids.push(parseAnd());
    }
    return kids.length === 1 ? kids[0] : { op: 'or', kids };
  }
  function parseAnd() {
    const kids = [parseAtom()];
    while (isWord(tokens[at], 'AND')) {
      at++;
      kids.push(parseAtom());
    }
    return kids.length === 1 ? kids[0] : { op: 'and', kids };
  }
  function parseAtom() {
    const token = tokens[at++];
    if (token === undefined) throw new Error('the expression ends too early');
    if (token === '(') {
      const inner = parseOr();
      if (tokens[at++] !== ')') throw new Error('a bracket is not closed');
      return inner;
    }
    if (token === ')' || ['AND', 'OR', 'WITH'].includes(token.toUpperCase())) throw new Error(`unexpected "${token}"`);
    if (isWord(tokens[at], 'WITH')) {
      at++;
      const exception = tokens[at++];
      if (!exception) throw new Error('"WITH" needs an exception name');
      return { op: 'id', id: `${token} WITH ${exception}` };
    }
    return { op: 'id', id: token };
  }

  const tree = parseOr();
  if (at < tokens.length) throw new Error(`unexpected "${tokens[at]}"`);
  return tree;
}

/** The same expression written one way, so "MIT/Apache-2.0" and "Apache-2.0 OR MIT" are counted together. */
function canonical(node, nested = false) {
  if (node.op === 'id') return node.id;
  const text = node.kids.map((kid) => canonical(kid, true)).sort().join(node.op === 'or' ? ' OR ' : ' AND ');
  return nested ? `(${text})` : text;
}

const LEVEL = { permissive: 0, review: 1, copyleft: 2, unknown: 3 };

function classify(id) {
  const base = id.split(' WITH ')[0];
  if (COPYLEFT.test(base)) return 'copyleft';
  if (id.includes(' WITH ')) return PERMISSIVE_WITH.has(id) ? 'permissive' : 'unknown';
  if (PERMISSIVE.has(base)) return 'permissive';
  // A LicenseRef-... is by definition not a licence this tool knows, so it is `unknown` and a failure.
  // The few special notices that have one set their level themselves and never come through here.
  if (REVIEW.has(base)) return 'review';
  return 'unknown';
}

/** Whether the package's own files contain the text of licence `id`. Where we have no marker, any file will do. */
function textPresent(id, files) {
  const marker = TEXT_MARKER[id.split(' WITH ')[0]];
  return files.length > 0 && (!marker || files.some((f) => marker.test(f.text)));
}

/** Picks which licences apply: all of an AND, and the best of an OR. Returns the ids and how bad the worst is. */
function elect(node, files) {
  if (node.op === 'id') {
    const rank = PREFERENCE.indexOf(node.id);
    return {
      ids: [node.id],
      level: LEVEL[classify(node.id)],
      missing: textPresent(node.id, files) ? [] : [node.id],
      rank: rank < 0 ? PREFERENCE.length : rank,
    };
  }
  const parts = node.kids.map((kid) => elect(kid, files));
  if (node.op === 'and') {
    return {
      ids: parts.flatMap((p) => p.ids),
      level: Math.max(...parts.map((p) => p.level)),
      missing: parts.flatMap((p) => p.missing),
      rank: Math.max(...parts.map((p) => p.rank)),
    };
  }
  // A choice: take the option whose text we have, then the mildest terms, then the one we list first.
  const key = (p) => [p.missing.length > 0 ? 1 : 0, p.level, p.rank];
  return parts.reduce((best, p) => {
    const a = key(p);
    const b = key(best);
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return a[i] < b[i] ? p : best;
    return best;
  });
}

// ---------------------------------------------------------------------------------------------
// Reading licence files out of a package folder

const LICENCE_FILE = /^(licen[cs]es?|copying|copyright|notice|unlicen[cs]e|patents)([^a-z0-9].*)?$/i;
const LICENCE_FOLDER = /^licen[cs]es?$/i;

function normalise(text) {
  return text
    .replace(/^\uFEFF/, '')
    .replace(/\r\n?/g, '\n')
    .split('\n')
    .map((line) => line.replace(/[ \t]+$/, ''))
    .join('\n')
    .replace(/\n+$/, '');
}

function readText(file) {
  const bytes = fs.readFileSync(file);
  if (bytes.includes(0)) return null;
  return normalise(bytes.toString('utf8'));
}

/** Two entries of a folder, in code-unit order of their names. */
const byName = (a, b) => cmp(a.name, b.name);

/** The licence and notice files at the top of a package folder, and in a licenses/ folder there. */
function findLicenceFiles(folder, declaredFile) {
  const found = new Map();
  const add = (file, label) => {
    const key = path.resolve(file).toLowerCase();
    if (found.has(key)) return;
    const text = readText(file);
    if (text && text.trim()) found.set(key, { name: label, text });
  };
  if (declaredFile) {
    const file = path.resolve(folder, declaredFile);
    if (fs.existsSync(file)) add(file, path.relative(folder, file).replaceAll('\\', '/'));
  }
  for (const entry of fs.readdirSync(folder, { withFileTypes: true }).sort(byName)) {
    if (entry.isFile() && LICENCE_FILE.test(entry.name)) {
      add(path.join(folder, entry.name), entry.name);
    } else if (entry.isDirectory() && LICENCE_FOLDER.test(entry.name)) {
      for (const inner of fs.readdirSync(path.join(folder, entry.name), { withFileTypes: true }).sort(byName)) {
        if (inner.isFile()) add(path.join(folder, entry.name, inner.name), `${entry.name}/${inner.name}`);
      }
    }
  }
  return [...found.values()];
}

/** Files with these endings are code or data, not licence texts, even when they are called licence.rs. */
const NOT_A_TEXT = /\.(rs|js|mjs|cjs|ts|mts|cts|tsx|jsx|json|toml|c|h|cc|cpp|hpp|py|svelte|html|css|map|ya?ml|lock|o|a|lib|dll|exe|wasm|png|svg|ico)$/i;
/** Folders that hold a package's tests, benchmarks and examples: what is in them does not ship with its code. */
const SKIPPED_FOLDERS = new Set(['tests', 'test', '__tests__', 'benches', 'bench', 'examples', 'example', 'fuzz', 'target', 'node_modules']);

/**
 * Licence-like files anywhere below a package's top folder (the top is findLicenceFiles' job) whose
 * text is not the text of a file already in `have`. A licence for a part of a package, such as the
 * Unicode data licence in regex-syntax's src/unicode_tables, is invisible to a look at the top only.
 * Folders of tests, benchmarks and examples, build output, nested packages and dot folders are skipped.
 */
function findNestedLicenceFiles(folder, have) {
  const known = new Set(have.map((f) => f.text));
  const found = [];
  const visit = (dir, insideLicenceFolder) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort(byName)) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name.startsWith('.') || SKIPPED_FOLDERS.has(entry.name.toLowerCase())) continue;
        visit(full, insideLicenceFolder || LICENCE_FOLDER.test(entry.name));
      } else if (entry.isFile() && (insideLicenceFolder || (LICENCE_FILE.test(entry.name) && !NOT_A_TEXT.test(entry.name)))) {
        const text = readText(full);
        if (!text || !text.trim() || known.has(text)) continue;
        known.add(text);
        found.push({ name: path.relative(folder, full).replaceAll('\\', '/'), text });
      }
    }
  };
  visit(folder, false);
  return found;
}

// ---------------------------------------------------------------------------------------------
// Components

/** @type {Array<{kind:string,name:string,version:string,license:string|null,source:string,repository:string|null,files:{name:string,text:string}[],ids:string[],level:number,why:string}>} */
const components = [];
const problems = [];

function problem(component, reason) {
  problems.push(`${component}: ${reason}`);
}

const joinWhy = (...parts) => parts.filter(Boolean).join('; ');

/**
 * Works out which licences apply to a component and complains about what a binary cannot carry.
 * `files` are the licence texts when the caller has them already (no folder to read then).
 */
function judge({ kind, name, version, license, folder, declaredFile, source, repository, why, supplied, files: given }) {
  const label = `${name} ${version} (${kind})`;
  const key = `${name}@${version}`;
  let files;
  try {
    files = given ?? findLicenceFiles(folder, declaredFile);
  } catch (error) {
    problem(label, `cannot read its folder ${folder}: ${error.message}`);
    return;
  }
  if (files.length === 0 && supplied) {
    files = supplied.files;
    why = `the published package has no licence text, so the text below is ${supplied.from}`;
  }
  if (!given) {
    // A licence for a part of the package (the Unicode data licence in regex-syntax, say) lies below the top.
    let nested;
    try {
      nested = findNestedLicenceFiles(folder, files);
    } catch (error) {
      problem(label, `cannot read below its top folder ${folder}: ${error.message}`);
      return;
    }
    const decision = NESTED_TEXTS[key];
    if (nested.length > 0) {
      const names = nested.map((f) => f.name).join(', ');
      if (!decision) {
        problem(label, `has a licence-like file below its top folder that no top-level text equals (${names}). Read it, then add '${key}' to NESTED_TEXTS to say whether it applies to code that is linked in and is carried`);
      } else if (decision.carry) {
        files = [...files, ...nested];
        why = joinWhy(why, `also carries ${names}: ${decision.why}`);
      } else {
        why = joinWhy(why, `looked at ${names} below its top folder and did not carry it: ${decision.why}`);
      }
    } else if (decision) {
      warn(`NESTED_TEXTS has an entry for ${key}, but its package has no such file below the top any more; remove the entry`);
    }
  }
  if (!license) {
    problem(label, declaredFile ? `declares only a licence file (${declaredFile}) and no licence expression; decide what it is and add '${key}' to CRATE_OVERRIDES` : 'declares no licence');
    return;
  }
  let tree;
  try {
    tree = parseExpression(license);
  } catch (error) {
    problem(label, `cannot read its licence expression "${license}": ${error.message}`);
    return;
  }
  const chosen = elect(tree, files);
  if (files.length === 0) {
    problem(label, `says "${license}" but its package contains no licence or notice file`);
    return;
  }
  for (const id of chosen.ids) {
    const level = classify(id);
    if (level === 'copyleft') problem(label, `licence "${id}" is copyleft and reaches a program handed out as a binary (declared: "${license}")`);
    if (level === 'unknown') problem(label, `licence "${id}" is not one this tool recognises (declared: "${license}"); decide whether it is acceptable and add it to the lists at the top of tools/licences.mjs`);
  }
  for (const id of chosen.missing) {
    problem(label, `says "${id}" but none of its files (${files.map((f) => f.name).join(', ')}) contains that licence's text`);
  }
  components.push({
    kind,
    name,
    version,
    license,
    declared: canonical(tree),
    source,
    repository,
    files,
    ids: chosen.ids,
    reviewIds: chosen.ids.filter((id) => classify(id) === 'review'),
    level: chosen.level,
    why: why ?? '',
  });
}

/** A component that is not judged from a package folder: the caller has read its texts and sets its level. */
function addSpecial(component) {
  components.push({
    repository: null,
    why: '',
    declared: component.license,
    ids: [component.license],
    reviewIds: [component.license],
    level: LEVEL.review,
    ...component,
  });
}

// ---- Rust crates

/** What the Rust compiler on the PATH is: its release, commit, the target it builds for, and where its files are. */
function rustInfo() {
  const hint = 'run `. .\\tools\\dev-env.ps1` first if you build without Microsoft\'s tools';
  const run = spawnSync('rustc', ['-vV'], { encoding: 'utf8' });
  if (run.error || run.status !== 0) die(`could not run rustc (the Rust standard library's notices come from the toolchain); ${hint}`);
  const field = (name) => new RegExp(`^${name}:\\s*(\\S+)`, 'm').exec(run.stdout)?.[1];
  const release = field('release');
  const commit = field('commit-hash');
  const date = field('commit-date');
  const host = field('host');
  if (!release || !commit || !host) die('rustc -vV did not say which release, commit and target it is; is this a Rust compiler?');
  const sysroot = spawnSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' });
  if (sysroot.error || sysroot.status !== 0 || !sysroot.stdout.trim()) die(`could not learn where the Rust toolchain keeps its files (rustc --print sysroot); ${hint}`);
  return { release, commit, date, host, sysroot: sysroot.stdout.trim() };
}

/**
 * What a target triple means for this tool: the architecture, and which C runtime the program is linked
 * with. gnullvm (llvm-mingw) and gnu (GCC's runtime) both load WebView2Loader.dll, but they link different
 * runtime code into the program, so they are told apart: only gnullvm has been looked at.
 */
function describeTarget(triple) {
  const arch = triple.split('-')[0];
  const windows = triple.split('-').includes('windows');
  const env = !windows ? null : triple.endsWith('-msvc') ? 'msvc' : triple.endsWith('-gnullvm') ? 'gnullvm' : triple.endsWith('-gnu') ? 'gnu' : null;
  return { triple, arch, windows, env };
}

function loadMetadata(options, target) {
  if (options.metadata) return JSON.parse(fs.readFileSync(options.metadata, 'utf8'));
  // --locked: listing licences must never change Cargo.lock.
  const run = spawnSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 512 * 1024 * 1024,
  });
  if (run.error) die(`could not run cargo (${run.error.message}); run \`. .\\tools\\dev-env.ps1\` first if you build without Microsoft's tools`);
  if (run.status !== 0) die(`cargo metadata failed:\n${run.stderr}`);
  return JSON.parse(run.stdout);
}

function crateSource(p) {
  if (!p.source) return 'a folder in this repository';
  if (p.source.startsWith('registry+') && p.source.includes('crates.io')) return `https://crates.io/crates/${p.name}/${p.version}`;
  if (p.source.startsWith('git+')) return p.source.slice(4);
  return p.source;
}

function collectCrates(metadata) {
  const byId = new Map(metadata.packages.map((p) => [p.id, p]));
  const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
  const members = new Set(metadata.workspace_members);
  const isProcMacro = (p) => p.targets.some((t) => t.kind.includes('proc-macro'));

  const roots = ROOT_CRATES.map((name) => {
    const p = metadata.packages.find((q) => q.name === name && members.has(q.id));
    if (!p) die(`the workspace has no package called "${name}", but this tool starts from it (ROOT_CRATES)`);
    return p;
  });

  const seen = new Set(roots.map((p) => p.id));
  const queue = roots.map((p) => p.id);
  let skippedMacros = 0;
  while (queue.length) {
    const id = queue.pop();
    const node = nodes.get(id);
    // A procedural macro runs in the compiler; what it depends on is not part of the program.
    if (isProcMacro(byId.get(id))) continue;
    for (const dep of node.deps) {
      if (!dep.dep_kinds.some((k) => k.kind === null)) continue; // build-only and dev-only
      if (!seen.has(dep.pkg)) {
        seen.add(dep.pkg);
        queue.push(dep.pkg);
      }
    }
  }

  const crates = [];
  for (const id of seen) {
    const p = byId.get(id);
    if (members.has(id)) continue; // ours
    if (isProcMacro(p)) {
      skippedMacros++;
      continue;
    }
    crates.push(p);
  }
  crates.sort((a, b) => cmp(a.name, b.name) || compareVersions(a.version, b.version));

  const suppliedFor = (p) => {
    const entry = SUPPLIED_TEXTS[`${p.name}@${p.version}`];
    if (!entry) return undefined;
    if (entry.file) {
      const file = path.join(root, entry.file);
      if (!fs.existsSync(file)) {
        problem(`${p.name} ${p.version} (Rust crate)`, `its licence text ${entry.file} is missing`);
        return undefined;
      }
      return { from: entry.from, files: [{ name: path.basename(entry.file), text: normalise(fs.readFileSync(file, 'utf8')) }] };
    }
    const lender = metadata.packages.find((q) => `${q.name}@${q.version}` === entry.borrow);
    if (!lender) {
      problem(`${p.name} ${p.version} (Rust crate)`, `its licence text was to be taken from ${entry.borrow}, which is no longer in the dependency list`);
      return undefined;
    }
    return { from: entry.from, files: findLicenceFiles(path.dirname(lender.manifest_path), lender.license_file) };
  };

  const usedOverrides = new Set();
  for (const p of crates) {
    const key = `${p.name}@${p.version}`;
    // An override only fills in a licence the crate does not declare; it never replaces one that is declared.
    const override = CRATE_OVERRIDES[key];
    const declares = typeof p.license === 'string' && p.license.trim() !== '';
    if (override && !declares) usedOverrides.add(key);
    judge({
      supplied: suppliedFor(p),
      kind: 'Rust crate',
      name: p.name,
      version: p.version,
      license: declares ? p.license : override?.license ?? null,
      folder: path.dirname(p.manifest_path),
      declaredFile: p.license_file,
      source: crateSource(p),
      repository: p.repository ?? null,
      why: override && !declares ? `the crate declares no licence expression; "${override.license}" is taken from CRATE_OVERRIDES: ${override.why}` : undefined,
    });
  }
  for (const key of Object.keys(CRATE_OVERRIDES)) {
    if (!usedOverrides.has(key)) warn(`CRATE_OVERRIDES has an entry for ${key} that is not used: the crate is not in the list any more, or it declares a licence itself; remove the entry`);
  }
  return { count: crates.length, skippedMacros, listed: crates };
}

// ---- npm packages

/** Files in ui/src that are read for imports. */
const SOURCE_EXTENSIONS = new Set(['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs', '.cjs', '.jsx', '.svelte']);
/** Files inside a package that can import other modules, and so are read. */
const CODE_EXTENSIONS = new Set(['.js', '.mjs', '.cjs', '.jsx', '.ts', '.mts', '.cts', '.tsx', '.svelte']);
/** Files a package may load that cannot import anything. */
const DATA_EXTENSIONS = new Set(['.json', '.css']);
/** What `./name` may stand for when a package imports it without an ending. */
const RESOLVE_ENDINGS = ['.js', '.mjs', '.cjs', '.json', '.ts', '.mts', '.cts'];

function* walk(folder) {
  for (const entry of fs.readdirSync(folder, { withFileTypes: true }).sort(byName)) {
    if (entry.name === 'node_modules' || entry.name === 'dist') continue;
    const full = path.join(folder, entry.name);
    if (entry.isDirectory()) yield* walk(full);
    else yield full;
  }
}

/**
 * What the scan below has to step over, in the order it is tried at each place in the code: a string
 * (or template), a regular-expression literal, a comment. A `/` starts a regular expression only where
 * a value is expected (after an operator, an opening bracket, a comma, a statement end or a keyword such
 * as `return`); anywhere else it is a division. Without this, the `//` in `/^\/\//` or the `/*` in
 * `/\/*$/` would be read as the start of a comment, and real code after it would be blanked.
 */
const STRING_LITERAL = /"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'|`(?:\\[\s\S]|[^`\\])*`/;
const REGEX_LITERAL = /(?<=(?:[(,=:[!&|?{};+\-*%<>~^]|\b(?:return|typeof|case|in|of|new|delete|void|throw|yield|await|else|do))\s*)\/(?![/*])(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n[])+\/[a-z]*/;
const COMMENT = /\/\/[^\n]*|\/\*[\s\S]*?\*\//;
const CODE_TOKENS = new RegExp(`(${STRING_LITERAL.source})|(${REGEX_LITERAL.source})|${COMMENT.source}`, 'g');

/** Code with its comments blanked and its strings and regular expressions left alone (a scan, not a parser: see importsOf). */
function withoutComments(code) {
  return code.replace(CODE_TOKENS, (whole, string, regex) => string ?? regex ?? ' ');
}

/**
 * Module specifiers a source file loads when it runs, each with whether it is also there once the
 * comments are blanked (`live`). `import type` is not a load. The patterns are not tied to the start of
 * a line, so several statements on one line and minified code (`import{a}from"x"`) are read too, and
 * `require("x")` and `import("x")` are loads as well, with the name in quotes or in a template literal
 * without a `${` (bundlers write strings that way). A specifier has no spaces, which keeps prose out.
 * It is a scan, not a parser. Doc comments are full of `import('./types.js')` and examples such as
 * `import { confirm } from '@tauri-apps/plugin-dialog'`; those come back with live: false, and the
 * callers do not fail on a name that cannot be found when it is not live. What the plain text yields
 * and what the comment-free text yields are both returned (a comment between the braces of an import
 * list can hide the statement from one scan and not from the other), so a comment never hides a
 * specifier; it can only make one not live.
 * `live` can be wrong too: a regular-expression literal in a place withoutComments does not take for
 * one (after a `)` or `}`, say) is read as a division and a `//` or `/*` inside it as a comment, which
 * blanks the code after it. So a name that is not live is never trusted to be a comment: the callers
 * still follow it when its package is installed (a list with one package too many is safe, one with
 * one too few is not) and ignore it only when the package is absent, which is what an example in a
 * doc comment looks like.
 */
function importsOf(code) {
  // A name has no spaces and none of the characters that only code has (`=`, `&`, `|`, `,`, brackets):
  // minified code is full of strings that end where the next one starts, and those are not names.
  const fixed = '([\'"])([^\'"\\s=&|,;(){}<>]+)\\1'; // 'x' or "x"
  const call = '([\'"`])((?:[^\'"`\\s$=&|,;(){}<>]|\\$(?!\\{))+)\\1'; // the same, or `x` (no ${ inside)
  const patterns = [
    // import a from 'x'; import {a} from"x"; import*as a from 'x'; import 'x'; not import.meta, not import type
    new RegExp(`(?<![\\w$.])import(?![\\w$.])(?!\\s+type\\b)\\s*(?:[^;'"\`()]*?\\bfrom\\s*)?${fixed}`, 'g'),
    // export * from 'x'; export {a} from"x"; export * as a from 'x'
    new RegExp(`(?<![\\w$.])export\\s*[*{][^;'"\`()]*?\\bfrom\\s*${fixed}`, 'g'),
    // import('x')
    new RegExp(`(?<![\\w$.])import\\s*\\(\\s*${call}\\s*\\)`, 'g'),
    // require('x')
    new RegExp(`(?<![\\w$.])require\\s*\\(\\s*${call}\\s*\\)`, 'g'),
  ];
  const scan = (text) => {
    const found = new Set();
    for (const pattern of patterns) for (const match of text.matchAll(pattern)) found.add(match[2]);
    return found;
  };
  const live = scan(withoutComments(code));
  return [...new Set([...scan(code), ...live])].map((specifier) => ({ specifier, live: live.has(specifier) }));
}

function packageOf(specifier) {
  const parts = specifier.split('/');
  return specifier.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0];
}

const isBare = (specifier) => !/^([./#$]|node:|virtual:|https?:)/.test(specifier);
const isInstalled = (name) => fs.existsSync(path.join(root, 'node_modules', name, 'package.json'));

/** Resolves a name under "exports" the way a browser build does. */
function resolveExports(pkg, subpath) {
  const conditions = new Set(['browser', 'module', 'import', 'production', 'style', 'default']);
  let table = pkg.exports;
  if (table === undefined) return null;
  if (typeof table === 'string' || Array.isArray(table) || !Object.keys(table).some((k) => k.startsWith('.'))) table = { '.': table };
  const pick = (target, star) => {
    if (typeof target === 'string') return star === undefined ? target : target.replaceAll('*', star);
    if (Array.isArray(target)) {
      for (const item of target) {
        const result = pick(item, star);
        if (result) return result;
      }
      return null;
    }
    if (target && typeof target === 'object') {
      for (const [condition, inner] of Object.entries(target)) {
        if (!conditions.has(condition)) continue;
        const result = pick(inner, star);
        if (result) return result;
      }
    }
    return null;
  };
  if (subpath in table) return pick(table[subpath]);
  let best = null;
  for (const key of Object.keys(table)) {
    const star = key.indexOf('*');
    if (star < 0) continue;
    const head = key.slice(0, star);
    const tail = key.slice(star + 1);
    if (subpath.startsWith(head) && subpath.endsWith(tail) && subpath.length >= key.length - 1 && (!best || head.length > best.head.length)) {
      best = { key, head, star: subpath.slice(head.length, subpath.length - tail.length) };
    }
  }
  return best ? pick(table[best.key], best.star) : null;
}

const isFile = (file) => fs.existsSync(file) && fs.statSync(file).isFile();

/** The file a relative import names: as written, with an ending added, or as a folder's index. */
function resolveRelative(from, specifier) {
  const base = path.resolve(path.dirname(from), specifier);
  const options = [base, ...RESOLVE_ENDINGS.map((e) => base + e), ...RESOLVE_ENDINGS.map((e) => path.join(base, `index${e}`))];
  return options.find(isFile);
}

/** What has been followed so far inside one package. A package is crawled again when a later one wants another subpath of it. */
const newCrawl = () => ({ requested: new Set(), visited: new Set(), externals: new Set(), internalSubpaths: new Set() });

/**
 * Follows the imports inside one npm package from the entry points the interface uses, and records
 * the other packages those files import. `own` is the package's folder in node_modules. A file that
 * cannot be found, or that is of a kind this tool cannot read, is a problem and not a silent skip.
 */
function crawlPackage(name, subpaths, own, state) {
  const pkg = JSON.parse(fs.readFileSync(path.join(own, 'package.json'), 'utf8'));
  const label = `${name} (npm)`;
  const queue = [];
  const entry = (subpath) => {
    const target = resolveExports(pkg, subpath);
    if (target === null && subpath === '.') return pkg.module ?? pkg.main ?? 'index.js';
    return target;
  };
  for (const subpath of subpaths) {
    if (state.requested.has(subpath)) continue;
    state.requested.add(subpath);
    const target = entry(subpath);
    if (!target) {
      problem(label, `the interface imports "${name}${subpath.slice(1)}" but the package's "exports" has no such entry`);
      continue;
    }
    queue.push(path.resolve(own, target));
  }
  while (queue.length) {
    const file = queue.pop();
    if (state.visited.has(file)) continue;
    state.visited.add(file);
    const where = path.relative(own, file).replaceAll('\\', '/');
    if (!isFile(file)) {
      problem(label, `an import leads to ${where}, which is not a file in the package`);
      continue;
    }
    const ending = path.extname(file).toLowerCase();
    if (DATA_EXTENSIONS.has(ending)) continue;
    if (!CODE_EXTENSIONS.has(ending)) {
      problem(label, `an import leads to ${where}, a ${ending || 'plain'} file that this tool cannot read for further imports; look at what it loads, then teach the tool or list the package by hand`);
      continue;
    }
    for (const { specifier, live } of importsOf(fs.readFileSync(file, 'utf8'))) {
      if (specifier.startsWith('.')) {
        const hit = resolveRelative(file, specifier);
        if (hit) queue.push(hit);
        else if (live) problem(label, `${where} imports "${specifier}", which is not a file in the package`);
      } else if (specifier.startsWith('#')) {
        // The package's own import map: a file of this package, so following it is harmless.
        const target = pkg.imports && resolveImports(pkg.imports, specifier);
        if (target && !target.endsWith('.d.ts')) queue.push(path.resolve(own, target));
      } else if (isBare(specifier)) {
        const other = packageOf(specifier);
        // A bare name that is not live is probably in a comment (a type, an example), but see importsOf:
        // it is followed when its package is installed, and ignored when there is no such package.
        if (!live && !isInstalled(other)) continue;
        if (other === name) {
          const sub = `.${specifier.slice(name.length)}`;
          if (!state.internalSubpaths.has(sub)) {
            state.internalSubpaths.add(sub);
            const target = entry(sub);
            if (target) queue.push(path.resolve(own, target));
          }
        } else {
          state.externals.add(`${other}\u0000.${specifier.slice(other.length)}`);
        }
      }
    }
  }
}

function resolveImports(table, specifier) {
  const hit = table[specifier];
  const pick = (target) => {
    if (typeof target === 'string') return target;
    if (target && typeof target === 'object') {
      for (const [condition, inner] of Object.entries(target)) {
        if (['browser', 'import', 'default', 'production'].includes(condition)) {
          const result = pick(inner);
          if (result) return result;
        }
      }
    }
    return null;
  };
  return hit === undefined ? null : pick(hit);
}

function collectNpm() {
  const lockFile = path.join(root, 'package-lock.json');
  const lock = JSON.parse(fs.readFileSync(lockFile, 'utf8'));
  const nodeModules = path.join(root, 'node_modules');

  // 1. What the interface imports.
  const wanted = new Map(); // package -> Set of subpaths ('.' or './core')
  const direct = new Set(); // packages the interface itself imports
  const want = (specifier) => {
    const name = packageOf(specifier);
    if (!wanted.has(name)) wanted.set(name, new Set());
    wanted.get(name).add(`.${specifier.slice(name.length)}`);
  };
  const sources = [...walk(path.join(root, 'ui', 'src')), path.join(root, 'ui', 'index.html')];
  for (const file of sources) {
    if (!fs.existsSync(file) || file.endsWith('.d.ts') || /\.(test|spec)\.[cm]?[jt]sx?$/.test(file)) continue;
    if (!SOURCE_EXTENSIONS.has(path.extname(file)) && !file.endsWith('.html')) continue;
    for (const { specifier, live } of importsOf(fs.readFileSync(file, 'utf8'))) {
      if (!isBare(specifier) || (!live && !isInstalled(packageOf(specifier)))) continue; // see importsOf
      want(specifier);
      direct.add(packageOf(specifier));
    }
  }
  // The Svelte compiler turns every component into calls on its runtime, which nothing imports by name.
  if (wanted.has('svelte')) {
    want('svelte/internal/client');
    want('svelte/internal/disclose-version');
  }

  // 2. Follow imports inside the packages, and into whatever they import. A package is looked at again
  //    whenever a later one asks it for a subpath that nothing has asked for before.
  const crawls = new Map();
  const importers = new Map(); // package -> Set of the packages that import it
  const todo = [...wanted.keys()];
  const done = new Set();
  while (todo.length) {
    const name = todo.pop();
    done.add(name);
    const own = path.join(nodeModules, name);
    if (!fs.existsSync(path.join(own, 'package.json'))) {
      if (!crawls.has(name)) problem(`${name} (npm)`, 'is imported by the interface but is not installed; run `npm ci` first');
      crawls.set(name, newCrawl());
      continue;
    }
    if (!crawls.has(name)) crawls.set(name, newCrawl());
    const state = crawls.get(name);
    const fresh = [...(wanted.get(name) ?? ['.'])].filter((subpath) => !state.requested.has(subpath));
    if (fresh.length === 0) continue;
    crawlPackage(name, fresh, own, state);
    for (const external of [...state.externals].sort(cmp)) {
      const [other, subpath] = external.split('\u0000');
      if (!wanted.has(other)) wanted.set(other, new Set());
      if (!importers.has(other)) importers.set(other, new Set());
      importers.get(other).add(name);
      if (!wanted.get(other).has(subpath) || !crawls.has(other)) {
        wanted.get(other).add(subpath);
        todo.push(other);
      }
    }
  }
  // Packages that are in the bundle without being imported by name.
  for (const name of Object.keys(NPM_EXTRA)) done.add(name);

  // 3. Describe each one from the lock file and from the installed copy.
  const names = [...done].sort(cmp);
  for (const name of names) {
    const own = path.join(nodeModules, name);
    const extra = NPM_EXTRA[name];
    if (!fs.existsSync(path.join(own, 'package.json'))) {
      if (extra) problem(`${name} (npm)`, 'is part of the built interface (NPM_EXTRA) but is not installed; run `npm ci` first');
      continue;
    }
    const pkg = JSON.parse(fs.readFileSync(path.join(own, 'package.json'), 'utf8'));
    const entry = lock.packages?.[`node_modules/${name}`];
    const label = `${name} ${pkg.version} (npm)`;
    if (!entry) {
      problem(label, 'is installed but is not in package-lock.json');
      continue;
    }
    if (entry.version !== pkg.version) {
      problem(label, `the lock file says ${entry.version} but ${pkg.version} is installed; run \`npm ci\``);
      continue;
    }
    const declared = typeof pkg.license === 'string' ? pkg.license : pkg.license?.type ?? (Array.isArray(pkg.licenses) ? pkg.licenses.map((l) => l.type).join(' OR ') : null);
    if (declared && entry.license && declared !== entry.license) {
      problem(label, `package.json says "${declared}" but the lock file says "${entry.license}"`);
      continue;
    }
    let files;
    let why;
    if (extra) {
      if (pkg.version !== extra.version) {
        problem(label, `NPM_EXTRA was written for ${name} ${extra.version}; read this version's ${extra.file} and the helper code it writes into the bundle, then update the entry`);
        continue;
      }
      const whole = readText(path.join(own, extra.file));
      const cut = whole ? whole.indexOf(extra.until) : -1;
      if (cut < 0) {
        problem(label, `${extra.file} has no "${extra.until}" line to cut at any more, so the text to carry is unknown; read it and update NPM_EXTRA`);
        continue;
      }
      files = [{ name: `${extra.file} (the part before "${extra.until}")`, text: normalise(whole.slice(0, cut)) }];
      why = extra.why;
    } else {
      const used = [...(wanted.get(name) ?? [])].map((s) => (s === '.' ? name : `${name}${s.slice(1)}`)).sort(cmp);
      const followed = crawls.get(name)?.visited.size ?? 0;
      why = direct.has(name)
        ? `imported by the interface as ${used.join(', ')} (${followed} files followed)`
        : `imported by ${[...(importers.get(name) ?? [])].sort(cmp).join(', ')} (${followed} files followed)`;
    }
    judge({
      kind: 'npm package',
      name,
      version: pkg.version,
      license: declared ?? entry.license ?? null,
      folder: own,
      declaredFile: null,
      source: entry.resolved ?? `https://www.npmjs.com/package/${name}/v/${pkg.version}`,
      repository: typeof pkg.repository === 'string' ? pkg.repository : pkg.repository?.url ?? null,
      files,
      why,
    });
  }
  return { count: names.length };
}

// ---- Other parts: code that is in the program or in the installer without being a package

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const sha256Text = (text) => sha256(Buffer.from(text, 'utf8'));

/** A text kept in the repository, with line ends made uniform; null, after saying why, if it is missing or is not the pinned text. */
function keptText(label, file, pinned) {
  const full = path.join(root, file);
  if (!fs.existsSync(full)) {
    problem(label, `its licence text ${file} is missing`);
    return null;
  }
  const text = normalise(fs.readFileSync(full, 'utf8'));
  if (pinned && sha256Text(text) !== pinned) {
    problem(label, `${file} is not the text that was read when its SHA-256 was written down in tools/licences.mjs (it is ${sha256Text(text)} now); read the new text, then update the pin`);
    return null;
  }
  return text;
}

const rel = (file) => path.relative(root, file).replaceAll('\\', '/');

/**
 * Microsoft's WebView2 loader, keyed to the webview2-com-sys crate (see LOADERS). It is always listed when
 * the crate is: builds with Microsoft's tools link WebView2LoaderStatic.lib into wowos.exe, builds for the
 * gnu targets need WebView2Loader.dll beside it, and the licence notice is owed either way. What is on
 * disk in target/release only has to agree with the crate's DLL; it never decides whether the loader is listed.
 */
function collectLoader(options, tinfo, crates) {
  const crate = crates.find((p) => p.name === 'webview2-com-sys');
  if (!crate) return;
  const key = `${crate.name}@${crate.version}`;
  const label = `Microsoft WebView2 loader (${key})`;
  const known = LOADERS[key];
  if (!known) {
    problem(label, `the crate carries Microsoft's loader, and only ${Object.keys(LOADERS).join(', ')} has been looked at. Read the licence of the SDK that this version carries, compare the x64 files with the SHA-256 in LOADERS, then add an entry for ${key}`);
    return;
  }
  if (tinfo.arch !== 'x86_64') {
    problem(label, `only the x86_64 build has been looked at (the crate's x64 folder); for ${tinfo.arch} compare the loader in that folder with the SHA-256 in LOADERS first`);
    return;
  }
  if (!tinfo.env) return; // already reported
  const folder = path.join(path.dirname(crate.manifest_path), 'x64');
  const check = (file, expected) => {
    if (!fs.existsSync(file)) {
      problem(label, `the crate has no ${path.basename(file)} in its x64 folder, which this tool expects`);
      return false;
    }
    const actual = sha256(fs.readFileSync(file));
    if (actual !== expected) {
      problem(label, `${path.basename(file)} in the crate has SHA-256 ${actual}, not the ${expected} that was read when LOADERS was written; read the licence of this SDK, then update LOADERS`);
      return false;
    }
    return true;
  };
  const dllOk = check(path.join(folder, 'WebView2Loader.dll'), known.dllSha256);
  const text = keptText(label, known.notice, null);
  if (!dllOk || !text) return;

  const common = 'Its licence (Microsoft Corporation, wording of the three-clause BSD licence) is not an SPDX identifier, so it is listed here for a person to read.';
  let kind;
  let why;
  if (tinfo.env === 'msvc') {
    if (!check(path.join(folder, 'WebView2LoaderStatic.lib'), known.libSha256)) return;
    if (options.loader && options.loader !== 'none') warn(`--loader ${options.loader} is ignored: a build with Microsoft's tools links the loader into wowos.exe, so there is no DLL to ship`);
    kind = 'static library linked into wowos.exe';
    why = `Microsoft's loader for the WebView2 runtime, linked into wowos.exe from WebView2LoaderStatic.lib of the webview2-com-sys crate (SHA-256 ${known.libSha256}); a build with Microsoft's tools ships no separate file. ${common}`;
  } else {
    // A build for the gnu targets loads WebView2Loader.dll at start-up, so the DLL goes beside wowos.exe.
    // It has to be the one this entry was written for, and it has to be there when a list is written.
    if (options.loader === 'none') {
      problem(label, 'a build for the gnu targets loads WebView2Loader.dll at start-up and the installer ships it, so --loader none is only accepted for a build with Microsoft\'s tools');
      return;
    }
    const candidates = options.loader
      ? [path.resolve(options.loader)]
      : [...(options.target ? [path.join(root, 'target', options.target, 'release', 'WebView2Loader.dll')] : []), path.join(root, 'target', 'release', 'WebView2Loader.dll')];
    const staged = candidates.find((c) => fs.existsSync(c));
    if (!staged) {
      const where = options.loader ? `the file given with --loader (${options.loader})` : candidates.map(rel).join(' or ');
      if (options.check) warn(`no WebView2Loader.dll found at ${where}; --check does not need it, but a list written for an installer does (the crate's own copy matches the pinned SHA-256)`);
      else problem(label, `a build for the gnu targets needs WebView2Loader.dll beside wowos.exe, and there is none at ${where}. Build first, or pass --loader <dll>`);
    } else if (sha256(fs.readFileSync(staged)) !== known.dllSha256) {
      problem(label, `${options.loader ? 'the file given with --loader' : rel(staged)} has SHA-256 ${sha256(fs.readFileSync(staged))}, not ${known.dllSha256}, the x64 loader of ${key}. It comes from another build of the loader; find the SDK it came from, read its licence, then add it to LOADERS (a stale file from an earlier build is the usual cause)`);
      return;
    }
    kind = 'file shipped beside wowos.exe (WebView2Loader.dll)';
    why = `Microsoft's loader for the WebView2 runtime, shipped beside wowos.exe as WebView2Loader.dll (SHA-256 ${known.dllSha256}, the x64 DLL of the webview2-com-sys crate). ${common}`;
  }
  addSpecial({
    kind,
    name: 'Microsoft WebView2 loader',
    version: known.sdk,
    license: known.license,
    source: known.source,
    files: [{ name: 'LICENSE.txt', text }],
    why,
  });
}

/**
 * The Rust project's notices for the standard library, which every program built with Rust carries inside it.
 * The page names a licence for each crate it lists (`License: MIT OR Apache-2.0`, ...). Each of those goes
 * through the same judgement as any other component's licence, so a release of Rust that adds a crate under
 * copyleft or unknown terms fails here instead of passing under the label of the first line. The page covers
 * every platform the standard library supports, so it can name a crate that is not linked on Windows (the
 * one under MPL-2.0 today is for another platform); it counts all the same.
 */
function collectRustRuntime(rust) {
  const docs = 'share/doc/rust';
  const label = `Rust standard library (rustc ${rust.release})`;
  const page = path.join(rust.sysroot, ...`${docs}/COPYRIGHT-library.html`.split('/'));
  // core's tables of Unicode data are under the Unicode licence of 1991-2024. The page names it but does
  // not contain it (the copy inside the page is another crate's, of 1991-2023); the toolchain keeps the text beside it.
  const unicode = path.join(rust.sysroot, ...`${docs}/licenses/Unicode-3.0.txt`.split('/'));
  for (const [file, name] of [[page, 'COPYRIGHT-library.html'], [unicode, 'licenses/Unicode-3.0.txt']]) {
    if (!fs.existsSync(file)) {
      problem(label, `the Rust toolchain has no ${docs}/${name}, which carries the notices for the standard library linked into every program; install a toolchain that has it (rustup's minimal profile does)`);
      return;
    }
  }
  const html = fs.readFileSync(page, 'utf8');
  const unicodeText = readText(unicode);
  if (!unicodeText || !unicodeText.trim()) {
    problem(label, `${docs}/licenses/Unicode-3.0.txt is empty or not a text file`);
    return;
  }

  // Each licence the page names, with what it names it for: a package, under its heading, or the
  // toolchain's own files, which come before the first package.
  const namedFor = new Map();
  let entry = 'the in-tree files';
  for (const m of html.matchAll(/<h3>\s*📦\s*([^<]+?)\s*<\/h3>|<b>License:<\/b>\s*([^<]+)/g)) {
    if (m[1] !== undefined) {
      entry = m[1];
      continue;
    }
    const value = m[2].replace(/\s+/g, ' ').trim();
    if (!namedFor.has(value)) namedFor.set(value, new Set());
    namedFor.get(value).add(entry);
  }
  const named = [...namedFor.keys()].sort(cmp);
  /** " for rug-1.30.0 and gmp-mpfr-sys-1.7.1": a person has to look those up, so the message names them. */
  const whose = (value) => {
    const entries = [...namedFor.get(value)].sort(cmp);
    const shown = entries.slice(0, 6).join(', ');
    return ` for ${shown}${entries.length > 6 ? ` and ${entries.length - 6} more` : ''}`;
  };
  if (named.length === 0) {
    problem(label, `${docs}/COPYRIGHT-library.html names no licence for any crate (no "License:" lines), so it cannot be told what the standard library is under; the page has a new layout and this tool has to be taught it`);
    return;
  }
  let level = LEVEL.permissive;
  const reviewIds = new Set();
  for (const value of named) {
    let tree;
    try {
      tree = parseExpression(value);
    } catch (error) {
      problem(label, `its notices name the licence "${value}"${whose(value)}, which this tool cannot read: ${error.message}`);
      continue;
    }
    const chosen = elect(tree, []); // no texts to look for here (the page is carried whole); only the terms are judged
    level = Math.max(level, chosen.level);
    for (const id of chosen.ids) {
      const kind = classify(id);
      if (kind === 'copyleft') problem(label, `its notices name the licence "${value}"${whose(value)}, where "${id}" is copyleft and reaches a program handed out as a binary. The page lists more than is linked into a program, so first find out whether that code is; this tool cannot tell`);
      else if (kind === 'unknown') problem(label, `its notices name the licence "${value}"${whose(value)}, where "${id}" is not one this tool recognises; decide whether it is acceptable and add it to the lists at the top of tools/licences.mjs`);
      else if (kind === 'review') reviewIds.add(id);
    }
  }

  const before = components.length;
  judge({
    kind: 'Rust standard library, statically linked into every build',
    name: 'Rust standard library',
    version: rust.release,
    license: '(Apache-2.0 OR MIT) AND Unicode-3.0',
    source: `https://github.com/rust-lang/rust/tree/${rust.commit}/library`,
    repository: 'https://www.rust-lang.org',
    files: [
      { name: 'COPYRIGHT-library.html (as text)', text: htmlToText(html) },
      { name: 'licenses/Unicode-3.0.txt', text: unicodeText },
    ],
    why: `the notices of core, alloc, std and of the crates std is built from, exactly as the toolchain ships them in ${docs}/COPYRIGHT-library.html (rustc ${rust.release}, commit ${rust.commit.slice(0, 9)}, ${rust.date}), converted from HTML to text, and the Unicode licence text that the toolchain keeps beside it; the code is in wowos.exe and wowos-guard.exe. The ${named.length} licence expressions the page names for its crates were each checked${reviewIds.size > 0 ? `; ${[...reviewIds].join(', ')} is named for a crate on the page (probably one for another platform)` : ''}`,
  });
  // The terms the page names for its crates count for the component as well.
  if (components.length > before) {
    const added = components[components.length - 1];
    added.level = Math.max(added.level, level);
    added.reviewIds = [...new Set([...added.reviewIds, ...reviewIds])];
  }
}

/** What an HTML page says, as plain text: <pre> blocks verbatim, other text with its spaces collapsed, entities decoded. */
function htmlToText(html) {
  const decode = (text) =>
    text.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, entity) => {
      if (entity[0] === '#') {
        const code = entity[1] === 'x' || entity[1] === 'X' ? parseInt(entity.slice(2), 16) : parseInt(entity.slice(1), 10);
        return Number.isFinite(code) && code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
      }
      return { amp: '&', lt: '<', gt: '>', quot: '"', apos: '\'', nbsp: ' ' }[entity.toLowerCase()] ?? whole;
    });
  const blocks = [];
  let text = html.replace(/<pre[^>]*>([\s\S]*?)<\/pre>/gi, (_, body) => {
    blocks.push(body);
    return `\u0001${blocks.length - 1}\u0001`;
  });
  text = text
    .replace(/<head[\s\S]*?<\/head>/i, '')
    .replace(/<a\s[^>]*?href="([^"]*)"[^>]*>([\s\S]*?)<\/a>/gi, (_, href, label) => {
      const shown = label.replace(/<[^>]+>/g, '').trim();
      return !shown || shown === href || href.startsWith('#') ? shown || href : `${shown} (${href})`;
    })
    .replace(/<h1[^>]*>/gi, '\n\n')
    .replace(/<h2[^>]*>/gi, '\n\n## ')
    .replace(/<h3[^>]*>/gi, '\n\n### ')
    .replace(/<\/h[1-6]>/gi, '\n')
    .replace(/<summary[^>]*>/gi, '\nFile: ')
    .replace(/<li[^>]*>/gi, '\n- ')
    .replace(/<\/?(?:p|div|ul|ol|details|summary|br|li|table|tr)[^>]*>/gi, '\n')
    .replace(/<[^>]+>/g, '');
  text = decode(text)
    .replace(/\u{1F4E6}\s*/gu, '')
    .split('\n')
    .map((line) => line.replace(/\s+/g, ' ').trim())
    .join('\n')
    .replace(/\n{2,}/g, '\n') // one line per paragraph, then a blank line before each heading and each notice file
    .replace(/\n(#{2,3} |File: )/g, '\n\n$1');
  text = text.replace(/\u0001(\d+)\u0001/g, (_, index) => `\n${decode(blocks[Number(index)]).replace(/^\s*\n/, '').replace(/\s+$/, '')}\n`);
  return normalise(text).replace(/^\n+/, '');
}

/** The llvm-mingw folders in .toolchain (the pinned one, normally), if the toolchain is here. */
function toolchainFolders() {
  const base = path.join(root, '.toolchain');
  if (!fs.existsSync(base)) return [];
  return fs.readdirSync(base, { withFileTypes: true })
    .filter((e) => e.isDirectory() && e.name.startsWith('llvm-mingw-'))
    .map((e) => path.join(base, e.name))
    .sort(cmp);
}

/** From the rule above "Legacy LLVM License" to the end of llvm-mingw's LICENSE.TXT. */
function legacyBlock(text) {
  const lines = normalise(text).split('\n');
  const at = lines.findIndex((line) => line.startsWith('Legacy LLVM License'));
  return at < 1 ? null : lines.slice(at - 1).join('\n');
}

/**
 * Builds for the gnullvm target link the mingw-w64 runtime into the program statically, and its own notice
 * file asks for the notices to travel with the binary (see MINGW_RUNTIME for the whole reasoning).
 */
function collectMingw(tinfo) {
  if (tinfo.env !== 'gnullvm') return;
  const label = `MinGW-w64 runtime (${MINGW_RUNTIME.release})`;
  const runtime = keptText(label, MINGW_RUNTIME.runtime.file, MINGW_RUNTIME.runtime.sha256);
  const legacy = keptText(label, MINGW_RUNTIME.legacy.file, MINGW_RUNTIME.legacy.sha256);
  // The toolchain's own copies, when it is here: a new release of it has to be read before it is used.
  for (const folder of toolchainFolders()) {
    const theirs = path.join(folder, ...MINGW_RUNTIME.runtime.inToolchain.split('/'));
    if (fs.existsSync(theirs) && sha256Text(normalise(fs.readFileSync(theirs, 'utf8'))) !== MINGW_RUNTIME.runtime.sha256) {
      problem(label, `${rel(folder)} ships a COPYING.MinGW-w64-runtime.txt that differs from the one kept in ${MINGW_RUNTIME.runtime.file}; read the new one, then update the kept copy, its pin and the release name in MINGW_RUNTIME`);
    }
    const licenceFile = path.join(folder, MINGW_RUNTIME.legacy.inToolchain);
    if (fs.existsSync(licenceFile)) {
      const block = legacyBlock(fs.readFileSync(licenceFile, 'utf8'));
      if (block === null || sha256Text(block) !== MINGW_RUNTIME.legacy.sha256) {
        problem(label, `the legacy LLVM licence block in ${rel(folder)}/${MINGW_RUNTIME.legacy.inToolchain} differs from the one kept in ${MINGW_RUNTIME.legacy.file}; read the new one, then update the kept copy and its pin`);
      }
    }
  }
  if (!runtime || !legacy) return;
  addSpecial({
    kind: 'C runtime statically linked into wowos.exe and wowos-guard.exe by the gnullvm toolchain',
    name: 'MinGW-w64 runtime',
    version: MINGW_RUNTIME.release,
    license: 'LicenseRef-MinGW-w64-runtime',
    source: 'https://www.mingw-w64.org (the text is the one the toolchain ships, kept in src-tauri/installer/notices)',
    files: [
      { name: 'COPYING.MinGW-w64-runtime.txt', text: runtime },
      { name: 'LICENSE.TXT, legacy LLVM licence block', text: legacy },
    ],
    why: 'start-up code, math and string helpers that a build for the gnullvm target links in statically; the runtime\'s own notice file asks for its text to travel with the binary, so all of it is carried (its Wine-derived headers are compile-time only). LLVM libunwind and compiler-rt, also linked in, are Apache-2.0 WITH LLVM-exception, which waives the notice conditions for object code, so nothing is owed for them; the legacy University of Illinois/NCSA text that llvm-mingw keeps for runtime files that were not relicensed is carried to be safe. winpthreads and libc++ are not linked (read from the built programs of the gnullvm target).',
  });
}

/** What the installer itself embeds from the Tauri bundler (see INSTALLER_PARTS). */
function collectInstallerParts() {
  const label = 'the installer (code the Tauri bundler embeds)';
  const cli = path.join(root, 'node_modules', '@tauri-apps', 'cli', 'package.json');
  if (!fs.existsSync(cli)) {
    problem(label, '@tauri-apps/cli is not installed, so it is not known which NSIS toolset the installer is built with; run `npm ci` first');
    return;
  }
  const version = JSON.parse(fs.readFileSync(cli, 'utf8')).version;
  if (version !== INSTALLER_PARTS.cli) {
    problem(label, `INSTALLER_PARTS was written for @tauri-apps/cli ${INSTALLER_PARTS.cli}; ${version} is installed and may embed other NSIS plug-ins. Build an installer, read the plug-ins makensis lists, check each licence, then update INSTALLER_PARTS and docs/ASSETS.md`);
    return;
  }
  for (const part of INSTALLER_PARTS.parts) {
    const text = keptText(`${part.name} ${part.version}`, part.file, part.sha256);
    if (!text) continue;
    judge({
      kind: 'code inside the installer, not in the program',
      name: part.name,
      version: part.version,
      license: part.license,
      source: part.source,
      repository: part.repository,
      files: [{ name: path.basename(part.file), text }],
      why: part.why,
    });
  }
}

// ---------------------------------------------------------------------------------------------
// The output

/** SHA-256 of a text file with its line ends made uniform, so a checkout that turned LF into CRLF hashes the same. */
function shaOfLines(file) {
  return sha256Text(fs.readFileSync(file, 'utf8').replace(/\r\n?/g, '\n'));
}

function wrap(items, indent, width = 100) {
  const lines = [];
  let line = indent;
  for (const [i, item] of items.entries()) {
    const piece = i < items.length - 1 ? `${item}, ` : item;
    if (line.length + piece.length > width && line.trim()) {
      lines.push(line.trimEnd());
      line = indent;
    }
    line += piece;
  }
  lines.push(line.trimEnd());
  return lines.join('\n');
}

function render(target, rust, counts) {
  // Each distinct text once, however many components use it.
  const texts = new Map();
  for (const c of components) {
    for (const f of c.files) {
      if (!texts.has(f.text)) texts.set(f.text, { text: f.text, users: [] });
      texts.get(f.text).users.push(`${c.name} ${c.version}`);
    }
  }
  const ordered = [...texts.values()].sort((a, b) => b.users.length - a.users.length || cmp(a.text, b.text));
  ordered.forEach((t, i) => (t.id = `T${String(i + 1).padStart(3, '0')}`));

  const tally = (pick) => {
    const counts = new Map();
    for (const c of components) for (const key of new Set(pick(c))) counts.set(key, (counts.get(key) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => b[1] - a[1] || cmp(a[0], b[0]));
  };
  const table = (rows) => rows.map(([name, n]) => `  ${String(n).padStart(4)}  ${name}`).join('\n');
  const review = components.filter((c) => c.level >= LEVEL.review);

  const out = [];
  out.push('THIRD-PARTY LICENCES');
  out.push('====================');
  out.push('');
  out.push('WowOS is built from its own code and from the open-source components listed in this file.');
  out.push('Each is used under the licence named beside it. As those licences require, the licence and');
  out.push('notice texts that come with each component are reproduced in full in section 4.');
  out.push('');
  out.push('Besides packages, the list covers what else is inside WowOS or its installer: the Microsoft');
  out.push('WebView2 loader, the Rust standard library, the mingw-w64 runtime (builds with llvm-mingw),');
  out.push('the helper code Vite writes into the interface, and the NSIS plug-in inside the setup file.');
  out.push('Not listed: WowOS\'s own code, and the WebView2 runtime, which is part of Windows 11 and is');
  out.push('not distributed with WowOS.');
  out.push('');
  out.push('This file is generated by tools/licences.mjs from the files the program is built from.');
  out.push('Do not edit it; run the tool again.');
  out.push('');
  out.push(`  Built for:             ${target}`);
  out.push(`  Rust toolchain:        rustc ${rust.release} (${rust.commit.slice(0, 9)} ${rust.date}), the standard library's notices are its own`);
  out.push(`  Cargo.lock:            sha256 ${shaOfLines(path.join(root, 'Cargo.lock'))}`);
  out.push(`  package-lock.json:     sha256 ${shaOfLines(path.join(root, 'package-lock.json'))}`);
  out.push('');
  out.push('');
  out.push('1. SUMMARY');
  out.push('----------');
  out.push('');
  out.push(`  ${counts.crates} Rust crates, ${counts.npm} npm packages, ${counts.other} other component${counts.other === 1 ? '' : 's'}: ${components.length} components.`);
  out.push(`  (${counts.skippedMacros} procedural-macro crates are left out: they run inside the compiler and none of their code is in the program.)`);
  out.push('');
  out.push('  Components per licence that applies. Where a component offers a choice and its package has the');
  out.push('  text of more than one option, the option is taken in this order:');
  out.push(`  ${PREFERENCE.join(', ')}.`);
  out.push('  A component under "A AND B" counts under both. Every text found in a package is reproduced in');
  out.push('  section 4 whichever option is counted.');
  out.push('');
  out.push(table(tally((c) => c.ids)));
  out.push('');
  out.push('  Components per licence as declared (alternatives sorted, "/" read as "OR"):');
  out.push('');
  out.push(table(tally((c) => [c.declared])));
  out.push('');
  out.push('');
  out.push('2. TERMS THAT A PERSON SHOULD READ');
  out.push('----------------------------------');
  out.push('');
  if (review.length === 0) {
    out.push('  None.');
  } else {
    out.push('  These are not copyleft in the sense that reaches the whole program, but they carry terms that');
    out.push('  apply to the files they cover (for MPL-2.0: the source of those files must stay available,');
    out.push('  and the source of each version used is at the address shown), or they are a notice that is not');
    out.push('  a standard licence identifier. Each one is entered in ACCEPTED_REVIEW in tools/licences.mjs,');
    out.push('  the table for these terms, unless it says otherwise.');
    out.push('');
    for (const c of review) {
      const unaccepted = c.reviewIds.filter((id) => !(id in ACCEPTED_REVIEW));
      out.push(`  ${c.name} ${c.version}  -  ${c.license}${unaccepted.length > 0 ? `   [NOT YET ACCEPTED: ${unaccepted.join(', ')}]` : ''}`);
      out.push(`      Source: ${c.source}`);
      if (c.why) out.push(`      Note:   ${c.why}`);
    }
  }
  out.push('');
  out.push('');
  out.push('3. COMPONENTS');
  out.push('-------------');
  out.push('');
  out.push('  Each line says what the component is, the licence it declares, where it comes from, and which');
  out.push('  texts in section 4 are its own (T-numbers).');
  out.push('');
  for (const c of components) {
    out.push(`${c.name} ${c.version}`);
    out.push(`    Kind:      ${c.kind}`);
    out.push(`    Licence:   ${c.license}`);
    out.push(`    From:      ${c.source}`);
    if (c.repository && c.repository !== c.source) out.push(`    Project:   ${c.repository}`);
    if (c.why) out.push(`    Note:      ${c.why}`);
    out.push(`    Texts:     ${c.files.map((f) => `${texts.get(f.text).id} (${f.name})`).join(', ')}`);
    out.push('');
  }
  out.push('');
  out.push('4. LICENCE AND NOTICE TEXTS');
  out.push('---------------------------');
  out.push('');
  out.push('  Each text is shown once, followed by the components whose packages contain it.');
  out.push('');
  for (const t of ordered) {
    out.push('='.repeat(100));
    out.push(`${t.id}   (${t.users.length} component${t.users.length === 1 ? '' : 's'})`);
    out.push('='.repeat(100));
    out.push('');
    out.push(t.text);
    out.push('');
    out.push('Used by:');
    out.push(wrap([...new Set(t.users)], '  '));
    out.push('');
    out.push('');
  }
  return `${out.join('\n')}\n`;
}

// ---------------------------------------------------------------------------------------------

const options = parseArgs(process.argv.slice(2));
const rust = rustInfo();
const target = options.target ?? rust.host;
const tinfo = describeTarget(target);
console.log(`licences: listing for ${target} (rustc ${rust.release})`);

if (!tinfo.windows) problem(`target ${target}`, 'is not a Windows target, and this tool lists what is inside the Windows program');
else if (!tinfo.env) problem(`target ${target}`, 'is neither an msvc, a gnullvm nor a gnu target, so it is not known which C runtime is linked in');
else if (tinfo.env === 'gnu') {
  problem(`target ${target}`, 'is the plain gnu target, whose programs link GCC\'s runtime (libgcc, libgcc_eh, winpthreads, which Rust\'s toolchain for it ships in its self-contained folder). Only msvc and gnullvm builds have been looked at, and the notices they owe are not the ones a plain gnu build owes. Read what such a build links in, then teach this tool, or build with msvc or gnullvm');
}

const metadata = loadMetadata(options, target);
const crates = collectCrates(metadata);
const npm = collectNpm();
collectLoader(options, tinfo, crates.listed);
collectRustRuntime(rust);
collectMingw(tinfo);
collectInstallerParts();

// The release program that is on disk, if any, has to be the kind of build this list is for. What the
// list says about the loader, the C runtime and the standard library depends on the toolchain that
// built the program, and the compiler on the PATH is not always that one: rustup's default is often
// another toolchain than the one a terminal was set up for (tools/dev-env.ps1). A list that does not
// fit the program would go out with it, so a plain run stops here. --check (CI, which has no program
// and wants the list for its own toolchain) only says so.
if (tinfo.env) {
  const exe = path.join(root, 'target', ...(options.target ? [options.target] : []), 'release', 'wowos.exe');
  if (fs.existsSync(exe)) {
    const bytes = fs.readFileSync(exe);
    const mismatches = [];
    const loadsDll = bytes.includes('WebView2Loader.dll');
    if (loadsDll && tinfo.env === 'msvc') mismatches.push('it loads WebView2Loader.dll, which only builds for the gnu targets do, but this list is for an msvc build and says the loader is linked in');
    if (!loadsDll && tinfo.env !== 'msvc') mismatches.push('it does not load WebView2Loader.dll, so it was not built for a gnu target, but this list is for one and says the loader ships beside wowos.exe');
    // The standard library's own panic messages name the compiler's commit ("/rustc/<commit>/library/..."),
    // which is how a program built by one release shows against the notices of another.
    const builtBy = [...new Set([...bytes.toString('latin1').matchAll(/\/rustc\/([0-9a-f]{40})\//g)].map((m) => m[1]))];
    if (builtBy.length > 0 && !builtBy.includes(rust.commit)) mismatches.push(`it was built by the Rust compiler with commit ${builtBy[0].slice(0, 9)}, and the standard-library notices in this list are those of rustc ${rust.release} (commit ${rust.commit.slice(0, 9)})`);
    if (mismatches.length > 0) {
      const what = `${rel(exe)} is not the program this list is for (${target}, rustc ${rust.release}): ${mismatches.join('; and ')}. Run this in the terminal the build was made in (\`. .\\tools\\dev-env.ps1\` if you build without Microsoft's tools), or build again with the toolchain you list for`;
      if (options.check) warn(what);
      else problem('the program on disk', what);
    }
  }
}

// Weak-terms licences pass only once a person has accepted them. A person's own run shows them; CI fails.
for (const c of components) {
  const unaccepted = c.reviewIds.filter((id) => !(id in ACCEPTED_REVIEW));
  if (unaccepted.length === 0) continue;
  const what = `licence ${unaccepted.join(', ')} carries file-level or non-standard terms that nobody has accepted yet; read them, then add the licence to ACCEPTED_REVIEW in tools/licences.mjs`;
  if (options.check) problem(`${c.name} ${c.version}`, what);
  else warn(`${c.name} ${c.version}: ${what}`);
}

if (!fs.existsSync(path.join(root, 'ui', 'dist', 'index.html'))) {
  warn('ui/dist does not exist, so this list is from the interface sources and not from a build of them');
}
for (const message of warnings) console.warn(`licences: note: ${message}`);

if (problems.length > 0) {
  console.error(`\nlicences: ${problems.length} problem${problems.length === 1 ? '' : 's'}. Nothing was written.\n`);
  for (const p of problems) console.error(`  - ${p}`);
  console.error('');
  process.exit(1);
}

const other = components.length - crates.count - npm.count;
const text = render(target, rust, { crates: crates.count, npm: npm.count, other, skippedMacros: crates.skippedMacros });

const byLicence = new Map();
for (const c of components) for (const id of new Set(c.ids)) byLicence.set(id, (byLicence.get(id) ?? 0) + 1);
console.log(`licences: ${components.length} components (${crates.count} Rust crates, ${npm.count} npm packages, ${other} other); ${crates.skippedMacros} procedural-macro crates left out`);
for (const [id, n] of [...byLicence.entries()].sort((a, b) => b[1] - a[1] || cmp(a[0], b[0]))) console.log(`  ${String(n).padStart(4)}  ${id}`);
const flagged = components.filter((c) => c.level >= LEVEL.review);
if (flagged.length > 0) {
  console.log(`licences: ${flagged.length} for a person to read (file-level or non-standard terms):`);
  for (const c of flagged) console.log(`  - ${c.name} ${c.version}: ${c.license}`);
}

if (options.check) {
  console.log('licences: --check given, nothing written');
} else {
  fs.mkdirSync(path.dirname(options.out), { recursive: true });
  const partial = `${options.out}.partial`;
  fs.writeFileSync(partial, text);
  fs.renameSync(partial, options.out);
  console.log(`licences: wrote ${options.out} (${(Buffer.byteLength(text) / 1024).toFixed(0)} KB, ${new Set(components.flatMap((c) => c.files.map((f) => f.text))).size} distinct texts)`);
}
