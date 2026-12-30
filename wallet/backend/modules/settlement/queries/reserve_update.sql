-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.reserve_item r SET used = u.used,
    released_in = CASE WHEN u.released THEN $1 END
FROM jsonb_to_recordset($2::text::jsonb) AS u (batch text, used bigint, released boolean)
WHERE r.batch_id = u.batch AND r.released_in IS NULL
