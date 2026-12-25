-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.code, s.status, s.data, (extract(epoch FROM s.done_at) * 1000)::bigint, (extract(epoch FROM s.valid_until) * 1000)::bigint,
    coalesce(s.valid_until <= transaction_timestamp(), false)
FROM onboarding.step AS s WHERE s.application_id = $1
LIMIT 300
