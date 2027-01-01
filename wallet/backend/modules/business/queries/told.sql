-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Who made the order ($2) or the file or invoice ($3), while that person is a user of the company;
-- otherwise, and for everything else, its administrators.
WITH maker AS MATERIALIZED (
    SELECT m.party_id FROM business.member AS m
    WHERE m.account_id = $1 AND m.state = 'active' AND m.party_id IN (
        SELECT o.creator_id FROM business.orders AS o
            WHERE o.id = $2::text::uuid AND o.account_id = $1
        UNION ALL SELECT c.created_by FROM business.collection AS c
            WHERE c.id = $2::text::uuid AND c.account_id = $1
        UNION ALL SELECT f.creator_id FROM business.file AS f
            WHERE f.id = $3 AND f.account_id = $1
        UNION ALL SELECT i.created_by FROM business.invoice AS i
            WHERE i.id = $3 AND i.account_id = $1)
)
SELECT t.party_id FROM (
    SELECT k.party_id FROM maker AS k
    UNION SELECT m.party_id FROM business.member AS m
        WHERE m.account_id = $1 AND m.state = 'active' AND m.administer
            AND NOT EXISTS (SELECT 1 FROM maker)
) AS t ORDER BY t.party_id LIMIT 100
