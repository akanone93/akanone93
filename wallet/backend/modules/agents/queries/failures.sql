-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH failed AS (
    SELECT t.at FROM agents.training_attempt AS t WHERE t.party_id = $1 AND NOT t.passed
        AND t.attempt_id > coalesce((SELECT max(p.attempt_id) FROM agents.training_attempt AS p
            WHERE p.party_id = $1 AND p.passed), 0))
SELECT count(*), CASE WHEN count(*) >= $2
        AND max(f.at) + $3::bigint * interval '1 second' > clock_timestamp()
    THEN date_trunc('milliseconds', max(f.at) + $3::bigint * interval '1 second') END
FROM failed AS f
LIMIT 1
