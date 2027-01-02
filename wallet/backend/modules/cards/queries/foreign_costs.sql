-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.currency, sum(f.billing_minor)::text, sum(f.fee_minor)::text,
    coalesce(sum(f.billing_minor - f.fee_minor - f.reference_minor), 0)::text,
    count(*) FILTER (WHERE f.reference_minor IS NULL)
FROM cards.foreign_payment AS f
WHERE f.holder = $1 AND f.cleared_ms >= $2 AND f.cleared_ms < $3
GROUP BY f.currency ORDER BY f.currency LIMIT 20
