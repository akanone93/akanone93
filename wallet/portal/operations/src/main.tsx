// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '@wallet/portal-kit/messages';
import { start } from '@wallet/portal-kit/start';
import { House } from 'lucide-react';

const { name, home, sections, today } = en.operations;

start({ name, home, sectionsLabel: sections, sections: [{ to: '/', label: today.nav, icon: House }] }, today);
