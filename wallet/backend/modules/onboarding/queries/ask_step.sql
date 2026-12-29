-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.closure_step SET asked_at = transaction_timestamp()
WHERE closure_id = $1 AND step = $2 AND done_at IS NULL
