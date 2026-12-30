// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import root from '../../package.json';
import kit from '../package.json';
import { check, checkApp, checkKit, checkPage } from '../tools/policy.ts';
import { readSources } from '../tools/take.ts';

const { standard } = readSources();
const app = (text: string, path = 'operations/src/a.tsx') => checkApp({ path, text });
const part = (text: string) => checkKit({ path: 'kit/src/app/a.tsx', text }, standard);

describe('only the kit', () => {
  // Verifies: UIX-001.
  test('the portal as it stands has no fault', () => {
    expect(check()).toEqual([]);
  });

  // Verifies: UIX-001.
  test.each([
    'const a = <div className="p-4" />;',
    'const a = <div style={{ color: 1 }} />;',
    "const c = '#ff0000';",
    "const c = 'rgb(1, 2, 3)';",
    "document.body.style.color = 'red';",
    "import { X } from 'react-icons';",
    "import '@fontsource/roboto/400.css';",
    "import './own.css';\nimport x from './../../other';",
  ])('an application is refused: %s', (text) => {
    expect(app(text)).not.toEqual([]);
  });

  // Verifies: UIX-001.
  test('an application holds no stylesheet, font or picture', () => {
    expect(app('', 'operations/src/own.css')).toHaveLength(1);
  });

  // Verifies: UIX-001.
  test.each([
    "const c = '#123456';",
    "const c = 'rgb(1, 2, 3)';",
    "const c = 'bg-slate-800';",
    "const c = 'shadow-lg';",
    "const c = 'shadow-[0_0_9px_black]';",
    "const c = 'rounded-[9px]';",
    "const c = 'ease-in-out';",
    "import { X } from '@radix-ui/react-icons';",
  ])('a part of the kit is refused: %s', (text) => {
    expect(part(text)).not.toEqual([]);
  });

  // Verifies: UIX-001.
  test('the values of the standard pass', () => {
    expect(part("const c = 'bg-ink-850 text-mist-100 rounded-r-[4px] hover:bg-[#0050e6]';")).toEqual([]);
  });

  // Verifies: UIX-001.
  test.each([
    '<style>a{}</style>',
    '<link rel="stylesheet" href="/a.css">',
    '<script src="https://example.org/a.js"></script>',
    '<img src="//example.org/a.png">',
  ])('a page file is refused: %s', (text) => {
    expect(checkPage({ path: 'operations/index.html', text })).not.toEqual([]);
  });

  // Verifies: UIX-001.
  test('every package is pinned to one exact version', () => {
    for (const version of Object.values({ ...root.devDependencies, ...kit.dependencies })) {
      expect(version).toMatch(/^\d+\.\d+\.\d+$/);
    }
  });
});

describe('nothing leaves the page', () => {
  // Verifies: UIX-004, UIX-042, UIX-043.
  test.each([
    "fetch('/a');",
    'new WebSocket(u);'.replace('new WebSocket(', 'WebSocket('),
    "localStorage.setItem('a', b);",
    "sessionStorage.setItem('a', b);",
    'document.title = name;',
    "history.pushState(null, '', q);",
    'const a = <div dangerouslySetInnerHTML={x} />;',
    'el.innerHTML = note;',
  ])('a part of the kit is refused: %s', (text) => {
    expect(part(text)).not.toEqual([]);
  });

  // Verifies: UIX-061.
  test.each(["import { SafetyFrame } from '@wallet/portal-kit/app/safety';", 'const n = "Safety";'])(
    'a portal does not take the safety frame: %s',
    (text) => {
      expect(app(text)).not.toEqual([]);
    },
  );
});

// Verifies: PRT-532 (S), PRT-513 (S).
test('no portal makes a file, sends a message of the browser or copies by itself', () => {
  for (const text of [
    'const a = URL.createObjectURL(x)',
    "const b = new Blob(['a;b'])",
    'const c = <a download="rows.csv" href="x">Rows</a>',
    'link.download = name',
    'new Notification(name)',
    'navigator.clipboard.writeText(name)',
  ]) {
    expect(app(text), text).toHaveLength(1);
    expect(part(text), text).toHaveLength(1);
  }
  expect(checkKit({ path: 'kit/src/case/Ref.tsx', text: 'navigator.clipboard.writeText(id)' }, standard)).toEqual([]);
});
