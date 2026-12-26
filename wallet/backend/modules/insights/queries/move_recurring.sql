-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.recurring SET usual_amount = $3, last_date = $4::text::date,
    next_date = $5::text::date, account_id = $6,
    state = CASE WHEN state = 'stopped' THEN 'detected' ELSE state END
WHERE party_id = $1 AND id = $2::text::uuid AND state <> 'dismissed'
