// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { portalBuild } from '@wallet/portal-kit/vite';
import { defineConfig, type Plugin } from 'vite';
import { SECURITY_UNTIL, VERSION } from './src/release';

/** The server offers the version of the program that it serves, and names the end of its security corrections. */
const offered: Plugin = {
  name: 'portal-version',
  generateBundle() {
    const source = `${JSON.stringify({ version: VERSION, security_until: SECURITY_UNTIL })}\n`;
    this.emitFile({ type: 'asset', fileName: 'version.json', source });
  },
};

export default defineConfig({ ...portalBuild, plugins: [...(portalBuild.plugins ?? []), offered] });
