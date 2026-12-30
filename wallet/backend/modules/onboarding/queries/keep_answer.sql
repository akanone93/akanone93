-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.answer (caller, operation, key, content, answer)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (caller, operation, key) DO NOTHING
