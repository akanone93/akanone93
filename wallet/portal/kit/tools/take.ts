// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Takes the files of the portal standard from its appendices into the kit, together with the
 * stylesheet of the extension. With --check it writes nothing and fails on any difference.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const PORTAL = resolve(import.meta.dir, '../..');
const DOCS = resolve(PORTAL, '../docs/ui');
export const KIT = join(PORTAL, 'kit');

const SPDX = [
  'SPDX-FileCopyrightText: 2026 Plux contributors',
  'SPDX-License-Identifier: LicenseRef-Wallet-Proprietary',
];

export const APPENDIX_PATHS = [
  'src/ui/index.css',
  'src/ui/primitives.tsx',
  'src/ui/kit.tsx',
  'src/ui/patterns.tsx',
  'src/ui/charts.tsx',
  'src/app/shell.tsx',
  'src/app/welcome.tsx',
  'src/app/coach.tsx',
  'src/app/Logo.tsx',
];

function once(text: string, old: string, now: string, what: string): string {
  if (text.split(old).length !== 2) throw new Error(`The standard has changed: ${what} was not found exactly once.`);
  return text.replace(old, () => now);
}

/** The one addition that portal-ui-extensions.md §3.2 names: a name for the button of Select. */
function addAriaLabel(text: string): string {
  const head = once(
    text,
    '  testId,\n  compact,\n}: {\n  label?: string;\n  value: T | null;',
    '  testId,\n  compact,\n  ariaLabel,\n}: {\n  label?: string;\n  ariaLabel?: string;\n  value: T | null;',
    'the head of Select',
  );
  return once(
    head,
    "<BSelect.Trigger className={cx(compact ? 'h-8 min-w-0 pl-3'",
    "<BSelect.Trigger aria-label={ariaLabel} className={cx(compact ? 'h-8 min-w-0 pl-3'",
    'the button of Select',
  );
}

function withHeader(path: string, text: string): string {
  const lines = path.endsWith('.css') ? SPDX.map((l) => `/* ${l} */`) : SPDX.map((l) => `// ${l}`);
  return `${lines.join('\n')}\n${text}`;
}

/** What every taken file of the kit has to contain, by its path in the kit. */
export function expected(standard: string, extensionCss: string): Map<string, string> {
  const found = [...standard.matchAll(/^## Appendix [A-I] · `([^`]+)`[\s\S]*?^```\w+\n([\s\S]*?)^```$/gm)];
  const names = found.map((m) => m[1]);
  if (names.join() !== APPENDIX_PATHS.join())
    throw new Error(`The standard has other appendix files: ${names.join(', ')}`);
  const files = new Map<string, string>();
  for (const [, path = '', body = ''] of found) {
    files.set(path, withHeader(path, path === 'src/ui/kit.tsx' ? addAriaLabel(body) : body));
  }
  files.set('src/ui/extensions.css', withHeader('src/ui/extensions.css', extensionCss));
  return files;
}

export function readSources(): { standard: string; extensionCss: string } {
  return {
    standard: readFileSync(join(DOCS, 'portal-ui-standard.md'), 'utf8'),
    extensionCss: readFileSync(join(DOCS, 'reference/src/ui/extensions.css'), 'utf8'),
  };
}

/** The paths that are missing in the folder or differ from their source. */
export function differences(files: Map<string, string>, folder: string): string[] {
  return [...files]
    .filter(([path, text]) => !existsSync(join(folder, path)) || readFileSync(join(folder, path), 'utf8') !== text)
    .map(([path]) => path);
}

export function write(files: Map<string, string>, folder: string): void {
  for (const [path, text] of files) {
    mkdirSync(dirname(join(folder, path)), { recursive: true });
    writeFileSync(join(folder, path), text);
  }
}

if (import.meta.main) {
  const { standard, extensionCss } = readSources();
  const files = expected(standard, extensionCss);
  if (process.argv.includes('--check')) {
    const changed = differences(files, KIT);
    for (const path of changed) console.error(`Differs from its source: kit/${path}`);
    process.exit(changed.length ? 1 : 0);
  }
  write(files, KIT);
}
