-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT count(*) FROM payment.program AS p
        WHERE p.party_id = $1 AND p.state = 'active' AND p.last_day >= $2::text::date) < $3,
    EXISTS (SELECT FROM payment.used_approval AS u WHERE u.approval_id = $4),
    (SELECT p.approval_id FROM payment.program AS p WHERE p.mandate_id = $5 AND p.party_id = $1)
LIMIT 1
