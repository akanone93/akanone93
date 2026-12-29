-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT case_id, party, movement, asked, answer_by,
    CASE WHEN state = 'asked' AND answer_by <= transaction_timestamp() THEN 'closed' ELSE state END
FROM risk.information_request WHERE id = $1 LIMIT 1
