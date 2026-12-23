// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { existsSync } from 'node:fs';
import { defineConfig } from '@playwright/test';

const local = process.env.PORTAL_CHROMIUM ?? '/opt/pw-browsers/chromium';

export default defineConfig({
  testDir: '../src',
  testMatch: '**/*.browser.ts',
  workers: 1,
  reporter: 'line',
  use: { baseURL: 'http://localhost:4613', launchOptions: existsSync(local) ? { executablePath: local } : {} },
  webServer: {
    command:
      'bunx vite build -c vite.config.ts --logLevel warn && bunx vite preview -c vite.config.ts --port 4613 --strictPort',
    url: 'http://localhost:4613',
    reuseExistingServer: false,
  },
});
