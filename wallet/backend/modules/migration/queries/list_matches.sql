-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT m.id, jsonb_strip_nulls(jsonb_build_object('matchId', m.id, 'line', m.line,
    'candidates', to_jsonb(string_to_array(m.candidates, ',')),
    'attributes', to_jsonb(string_to_array(m.attributes, ',')), 'state', m.state,
    'partyId', m.party_id))::text
FROM migration.match AS m JOIN migration.run AS r ON r.id = m.run_id AND r.generation = m.generation
WHERE m.run_id = $1 AND ($2::uuid IS NULL OR m.id > $2) ORDER BY m.id LIMIT $3
