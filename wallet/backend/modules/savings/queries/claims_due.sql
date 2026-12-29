-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM savings.claim AS c
WHERE c.state IN ('sending', 'received', 'information_needed', 'accepted')
    AND (c.asked_at IS NULL OR c.asked_at <= $1::text::timestamptz)
ORDER BY c.id
LIMIT 500
