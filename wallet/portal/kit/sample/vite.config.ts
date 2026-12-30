// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { defineConfig } from 'vite';
import { portalBuild } from '../vite.ts';

export default defineConfig({ ...portalBuild, root: import.meta.dirname });
