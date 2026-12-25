-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.merchant_ref, a.merchant_label, a.category, a.country, a.currency, a.billing_minor,
    a.decided_ms, a.earlier_ms
FROM (SELECT b.merchant_ref, b.merchant_label, b.category, b.country, b.currency,
        b.billing_minor, b.decided_ms, lead(b.decided_ms) OVER w AS earlier_ms, row_number() OVER w AS newest
    FROM cards.authorisation AS b
    WHERE b.card_id = $1 AND b.channel = 'online' AND b.state IN ('held', 'cleared', 'expired')
        AND b.merchant_ref IS NOT NULL
    WINDOW w AS (PARTITION BY b.merchant_ref ORDER BY b.decided_ms DESC)) AS a
WHERE a.newest = 1 AND a.earlier_ms IS NOT NULL
ORDER BY a.merchant_ref LIMIT 100
