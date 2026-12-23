// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { appendFileSync, cpSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { APPENDIX_PATHS, differences, expected, KIT, readSources } from '../tools/take.ts';

const { standard, extensionCss } = readSources();
const files = expected(standard, extensionCss);

describe('the files of the standard', () => {
  // Verifies: UIX-002.
  test('the kit holds them as its sources print them', () => {
    expect([...files.keys()]).toEqual([...APPENDIX_PATHS, 'src/ui/extensions.css']);
    expect(differences(files, KIT)).toEqual([]);
  });

  // Verifies: UIX-002.
  test('one added byte is a difference, and so is a missing file', () => {
    const copy = mkdtempSync(join(tmpdir(), 'kit-'));
    cpSync(join(KIT, 'src'), join(copy, 'src'), { recursive: true });
    appendFileSync(join(copy, 'src/ui/index.css'), ' ');
    rmSync(join(copy, 'src/app/Logo.tsx'));
    expect(differences(files, copy)).toEqual(['src/ui/index.css', 'src/app/Logo.tsx']);
    rmSync(copy, { recursive: true });
  });

  // Verifies: UIX-002.
  test('only Select gets the addition of the extension', () => {
    expect(files.get('src/ui/kit.tsx')).toContain('<BSelect.Trigger aria-label={ariaLabel}');
    expect(standard).not.toContain('<BSelect.Trigger aria-label={ariaLabel}');
  });

  // Verifies: UIX-002.
  test('a standard that no longer fits stops the program', () => {
    expect(() => expected(standard.replace('## Appendix C ·', '## Appendix Z ·'), extensionCss)).toThrow();
    expect(() => expected(standard.replace('  testId,\n  compact,\n}: {', '}: {'), extensionCss)).toThrow();
  });
});
