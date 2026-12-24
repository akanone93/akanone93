-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.prepared_at, c.expires_at,
    transaction_timestamp() < c.expires_at + coalesce(c.acts_at - c.approved_at, interval '0')
FROM staff.change AS c WHERE c.op = $1 AND c.ref = $2 AND c.state IN ('waiting', 'approved')
LIMIT 1
