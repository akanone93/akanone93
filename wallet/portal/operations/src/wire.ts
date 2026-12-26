// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { wireOf } from '@wallet/portal-kit/engine/wire';
import { ENUMS, MESSAGES } from './client.gen';

export type { Record_, Value } from '@wallet/portal-kit/engine/wire';
export const { fieldsOf, statesOf, fits } = wireOf({ messages: MESSAGES, enums: ENUMS });
