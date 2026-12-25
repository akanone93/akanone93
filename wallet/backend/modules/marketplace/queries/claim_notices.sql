-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.offer_notice (offer_id, party_id)
SELECT $1, u.id FROM unnest($2::text[]) AS u (id)
ON CONFLICT (offer_id, party_id) DO NOTHING
RETURNING party_id
