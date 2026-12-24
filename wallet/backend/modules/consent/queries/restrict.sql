-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.restriction (party_id, purpose, request_id)
SELECT r.party_id, p, r.id FROM consent.request AS r, unnest(r.purposes) AS p
WHERE r.id = $1::text::uuid ON CONFLICT DO NOTHING
