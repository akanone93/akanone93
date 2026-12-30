-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH claimed AS (
    INSERT INTO market.offer_notice (offer_id, party_id)
    SELECT $1, u.id FROM unnest($2::text[]) AS u (id)
    ON CONFLICT (offer_id, party_id) DO NOTHING
    RETURNING offer_id, party_id
), waiting AS (
    INSERT INTO market.marketing (offer_id, party_id)
    SELECT c.offer_id, c.party_id FROM claimed AS c
)
SELECT c.party_id FROM claimed AS c ORDER BY c.party_id
