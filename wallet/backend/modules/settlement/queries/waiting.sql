-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.id, b.state FROM settlement.batch b
WHERE b.state IN ('approved', 'paying', 'failed') AND (b.cut_at, b.id) >
    (to_timestamp(($1::bigint)::double precision / 1000), $2)
ORDER BY b.cut_at, b.id LIMIT 100
