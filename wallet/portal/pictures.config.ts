// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { defineConfig } from '@playwright/test';
import base from './playwright.config';

/** The comparison of pictures runs by itself: it holds only for the browser that drew the approved ones. */
export default defineConfig({ ...base, testMatch: 'pictures.spec.ts', testIgnore: [] });
