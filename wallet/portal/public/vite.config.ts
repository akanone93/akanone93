// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { defineConfig } from 'vite';

/** A program of its own without a framework: it loads only its script and its style (PRT-560, PRT-565). */
export default defineConfig({ build: { target: 'es2022', assetsInlineLimit: 0, modulePreload: { polyfill: false } } });
