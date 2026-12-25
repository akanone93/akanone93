-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH changed AS (
    UPDATE reach.preference AS p
    SET mode = $3, light = $4, calendar = $5, read_aloud = $6, speak_pin_digits = $7,
        ussd = $8, version = p.version + 1,
        updated_at = date_trunc('milliseconds', clock_timestamp())
    WHERE p.party_id = $1 AND p.version = $2
    RETURNING p.version
), added AS (
    INSERT INTO reach.preference
        (party_id, mode, light, calendar, read_aloud, speak_pin_digits, ussd)
    SELECT $1, $3, $4, $5, $6, $7, $8 WHERE $2 = 0
    ON CONFLICT (party_id) DO NOTHING
    RETURNING version
)
SELECT c.version FROM changed AS c UNION ALL SELECT a.version FROM added AS a
