-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.verification SET asked_at = date_trunc('milliseconds', transaction_timestamp())
WHERE id = $1
