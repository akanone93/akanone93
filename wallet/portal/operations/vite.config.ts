// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { portalBuild } from '@wallet/portal-kit/vite';
import { defineConfig, type Plugin } from 'vite';
import { VERSION } from './src/release';

/** The server offers the version of the program that it serves. */
const offered: Plugin = {
  name: 'portal-version',
  generateBundle() {
    this.emitFile({ type: 'asset', fileName: 'version.json', source: `${JSON.stringify({ version: VERSION })}\n` });
  },
};

export default defineConfig({ ...portalBuild, plugins: [...(portalBuild.plugins ?? []), offered] });
