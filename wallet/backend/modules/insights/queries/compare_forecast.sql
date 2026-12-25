-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.forecast SET
    actual_7 = CASE WHEN made_on = $4::text::date - 7 THEN coalesce(actual_7, $3)
        ELSE actual_7 END,
    actual_30 = CASE WHEN made_on = $4::text::date - 30 THEN coalesce(actual_30, $3)
        ELSE actual_30 END
WHERE party_id = $1 AND account_id = $2 AND currency = $5 AND NOT incomplete
    AND made_on IN ($4::text::date - 7, $4::text::date - 30)
