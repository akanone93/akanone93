-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The level of the platform only takes away: a trusted phone below the least level is limited.
-- A limited one is trusted again once a later assertion reaches that level. A level that is good
-- enough changes nothing on a trusted phone.
UPDATE identity.device SET assurance = $2::smallint, assurance_at = transaction_timestamp(),
    state = CASE WHEN $2::smallint < $3::smallint THEN 'limited' ELSE 'trusted' END
WHERE id = $1 AND ((state = 'trusted' AND $2::smallint < $3::smallint)
    OR (state = 'limited' AND ($2::smallint >= $3::smallint
        OR assurance IS DISTINCT FROM $2::smallint)))
