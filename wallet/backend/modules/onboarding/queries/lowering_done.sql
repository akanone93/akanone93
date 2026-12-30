-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.data_review SET lowered = true
WHERE id = $1 AND state = 'overdue' AND NOT lowered
