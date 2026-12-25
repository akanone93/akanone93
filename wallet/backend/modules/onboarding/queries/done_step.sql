-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.closure_step SET done_at = date_trunc('milliseconds', transaction_timestamp())
WHERE closure_id = $1 AND step = $2 AND done_at IS NULL
