// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { existsSync } from 'node:fs';
import { defineConfig } from '@playwright/test';

// A machine that brings its own browser names it here; elsewhere Playwright's own is used.
const local = process.env.PORTAL_CHROMIUM ?? '/opt/pw-browsers/chromium';

const serve = (app: string, port: number) => ({
  command: `bun run --filter @wallet/portal-${app} preview -- --port ${port} --strictPort`,
  url: `http://localhost:${port}`,
  reuseExistingServer: false,
});

export default defineConfig({
  testDir: 'e2e',
  testIgnore: 'pictures.spec.ts',
  workers: 1,
  reporter: 'line',
  use: { launchOptions: existsSync(local) ? { executablePath: local } : {} },
  webServer: [serve('operations', 4611), serve('business', 4612), serve('public', 4613)],
});
