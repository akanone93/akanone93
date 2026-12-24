-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.id FROM onboarding.verification AS v
WHERE v.result = 'requested' AND v.asked_at <= transaction_timestamp() - $1::bigint * interval '1 millisecond'
ORDER BY v.asked_at LIMIT $2
