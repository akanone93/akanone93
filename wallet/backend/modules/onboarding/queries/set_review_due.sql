-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET review_due_at = date_trunc('milliseconds', transaction_timestamp()) + $2::bigint * interval '1 millisecond' WHERE id = $1
