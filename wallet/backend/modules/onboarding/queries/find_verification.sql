-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.application_id, v.step, v.kind, v.result,
    v.requested_at <= transaction_timestamp() - $2::bigint * interval '1 millisecond'
FROM onboarding.verification AS v WHERE v.id = $1
LIMIT 1
