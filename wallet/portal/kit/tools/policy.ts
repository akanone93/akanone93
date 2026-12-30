// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Refuses colours, fonts, radii, shadows, easings, icon sets and packages that are not the kit's.
 * A portal application has no style of its own at all; a part of the kit uses the standard's values.
 */
import { readFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { APPENDIX_PATHS } from './take.ts';

const PORTAL = resolve(import.meta.dir, '../..');
export const APPS = ['operations', 'business', 'public'];

const APP_IMPORTS = /^(react|react-dom\/client|react-router|lucide-react|@wallet\/portal-kit(\/.+)?|\.\/.+)$/;
const KIT_IMPORTS =
  /^(react|react-dom\/client|react-router|lucide-react|framer-motion|@base-ui\/react\/[a-z-]+|@fontsource\/ibm-plex-(sans|mono)\/\d00\.css|\.\.?\/.+)$/;
/** Rows leave the portal only in files that the server makes, and nothing reaches the browser by itself. */
const GIVEN_AWAY: [RegExp, string][] = [
  [
    /\bcreateObjectURL\b|\bnew (Blob|File)\(|\bshowSaveFilePicker\b|\sdownload[=\s>]|\.download\b/,
    'a file made in the browser',
  ],
  [/\bnew Notification\b|\bshowNotification\b|\bsetAppBadge\b/, 'a message of the browser'],
];
/** The one place that copies: the button beside a reference. */
const COPIES = 'kit/src/case/Ref.tsx';
const COPY: [RegExp, string] = [/\bclipboard\b/, 'a copy without the button of the kit'];
const APP_REFUSED: [RegExp, string][] = [
  [/\bclassName\b/, 'a class of its own'],
  [/\bstyle\s*[=:{]|\.style\b|createElement\(\s*['"]style/, 'a style of its own'],
  [/#[0-9a-fA-F]{3,8}\b/, 'a colour of its own'],
  [/\b(rgba?|hsla?|oklab|oklch|color-mix)\(/, 'a colour of its own'],
  [/app\/safety|hatch-band|['"`>]Safety\b/, 'the frame or the name of the safety console'],
  [/\b(localStorage|sessionStorage|indexedDB)\b|document\.(cookie|title)|dangerouslySetInnerHTML/, 'storage or HTML'],
];
const KIT_REFUSED: [RegExp, string][] = [
  [/dangerouslySetInnerHTML|\b(inner|outer)HTML\b|insertAdjacentHTML/, 'HTML from data'],
  [/\b(fetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon)\b\s*\(/, 'a call of its own'],
  [
    /\b(sessionStorage|indexedDB)\b|document\.(cookie|title)\s*=|history\.(push|replace)State|\bcaches\./,
    'data kept in the browser',
  ],
];
/** The one file that may keep something in the browser: display settings only. */
const SETTINGS = 'kit/src/app/settings.ts';
const OTHER_PALETTE =
  /\b(bg|text|border|outline|ring|fill|stroke|from|via|to|shadow|accent|caret|decoration|divide)-(slate|gray|zinc|neutral|stone|red|yellow|lime|green|teal|cyan|indigo|purple|fuchsia|pink)-\d+/;
const NAMED_LOOK = /(?<![-\w[])(shadow-(2xs|xs|sm|md|lg|xl|2xl)|ease-(in|out|in-out|linear)|rounded-4xl|font-serif)\b/;

export type Source = { path: string; text: string };

function imports(text: string): string[] {
  return [...text.matchAll(/(?:\bfrom\s+|\bimport\s*\(?\s*)['"]([^'"]+)['"]/g)].map((m) => m[1] ?? '');
}

/** Faults of one source file of an application. */
export function checkApp({ path, text }: Source): string[] {
  if (!/\.tsx?$/.test(path)) return [`${path}: an application holds only TypeScript`];
  const faults = [...APP_REFUSED, ...GIVEN_AWAY, COPY]
    .filter(([rule]) => rule.test(text))
    .map(([, what]) => `${path}: ${what}`);
  for (const name of imports(text)) {
    if (!APP_IMPORTS.test(name) || name.includes('..')) faults.push(`${path}: import of ${name}`);
  }
  return faults;
}

/** Faults of a part of the kit that was not taken from a source: its values must be the standard's. */
export function checkKit({ path, text }: Source, standard: string): string[] {
  const faults = [...KIT_REFUSED, ...GIVEN_AWAY, ...(path === COPIES ? [] : [COPY])]
    .filter(([rule]) => rule.test(text))
    .map(([, what]) => `${path}: ${what}`);
  if (path !== SETTINGS && /\blocalStorage\b/.test(text)) faults.push(`${path}: data kept in the browser`);
  const allowed = standard.toLowerCase();
  const values = text.match(/#[0-9a-fA-F]{3,8}\b|\b(rgba?|hsla?|oklab|oklch)\([^)]*\)/g) ?? [];
  const arbitrary = text.match(/\b(shadow|drop-shadow|rounded(-[a-z]+)?|ease|font)-\[[^\]]*\]/g) ?? [];
  for (const value of [...values, ...arbitrary]) {
    if (!allowed.includes(value.toLowerCase())) faults.push(`${path}: ${value} is not in the standard`);
  }
  for (const rule of [OTHER_PALETTE, NAMED_LOOK]) {
    const hit = text.match(rule);
    if (hit) faults.push(`${path}: ${hit[0]} is not a token`);
  }
  for (const name of imports(text)) {
    if (!KIT_IMPORTS.test(name)) faults.push(`${path}: import of ${name}`);
  }
  return faults;
}

/** Faults of an application's page file: it loads nothing from elsewhere and has no style. */
export function checkPage({ path, text }: Source): string[] {
  const faults: string[] = [];
  if (/<style|\sstyle=|stylesheet/i.test(text)) faults.push(`${path}: a style of its own`);
  if (/(href|src)\s*=\s*["']([a-z]+:|\/\/)/i.test(text)) faults.push(`${path}: an address of another server`);
  return faults;
}

function sources(folder: string, pattern: string): Source[] {
  return [...new Bun.Glob(pattern).scanSync({ cwd: folder, onlyFiles: true })].sort().map((name) => ({
    path: relative(PORTAL, join(folder, name)),
    text: readFileSync(join(folder, name), 'utf8'),
  }));
}

/** Every fault of the portal folder. */
export function check(): string[] {
  const standard = readFileSync(join(PORTAL, '../docs/ui/portal-ui-standard.md'), 'utf8');
  const taken = new Set([...APPENDIX_PATHS, 'src/ui/extensions.css'].map((p) => `kit/${p}`));
  const own = sources(join(PORTAL, 'kit/src'), '**/*').filter(
    (s) => !taken.has(s.path) && !/\.(test|browser)\.tsx?$/.test(s.path),
  );
  const apps = APPS.flatMap((app) => [
    ...sources(join(PORTAL, app, 'src'), '**/*').flatMap(checkApp),
    ...sources(join(PORTAL, app), 'index.html').flatMap(checkPage),
    ...sources(join(PORTAL, app, 'public'), '**/*').flatMap((s) =>
      s.path.endsWith('.svg') ? checkKit(s, standard) : [`${s.path}: only the mark belongs here`],
    ),
  ]);
  return [...own.flatMap((s) => checkKit(s, standard)), ...apps];
}

if (import.meta.main) {
  const faults = check();
  for (const fault of faults) console.error(fault);
  process.exit(faults.length ? 1 : 0);
}
