-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What the loans and reservations of a borrower take in one currency, in all and in one group.
SELECT LEAST(coalesce(sum(e.amount_minor), 0), 9223372036854775807)::bigint,
    LEAST(coalesce(sum(e.amount_minor) FILTER (WHERE e.exposure_group = $3), 0), 9223372036854775807)::bigint
FROM lending.exposure AS e
WHERE e.borrower = $1 AND e.currency = $2 AND e.state <> 'released'
LIMIT 1
