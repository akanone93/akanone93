-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The owners of a merchant, and who works at the till of a payment.
SELECT party FROM (
    SELECT m.party_id AS party FROM merchants.merchant AS m WHERE m.id = $1
    UNION SELECT a.party_id FROM merchants.person_access AS a
        JOIN merchants.merchant AS m ON m.row_id = a.merchant_row
        WHERE m.id = $1 AND a.role = 'owner' AND a.active
    UNION SELECT w.party_id FROM merchants.shift AS w
        JOIN merchants.till AS t ON t.row_id = w.till_row
        JOIN merchants.shop AS s ON s.row_id = t.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
        WHERE m.id = $1 AND t.id = $2 AND w.closed_at IS NULL
) AS told ORDER BY party LIMIT 100
