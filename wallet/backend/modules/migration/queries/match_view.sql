-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT m.run_id, jsonb_strip_nulls(jsonb_build_object('matchId', m.id, 'line', m.line,
    'candidates', to_jsonb(string_to_array(m.candidates, ',')),
    'attributes', to_jsonb(string_to_array(m.attributes, ',')), 'state', m.state,
    'partyId', m.party_id))::text
FROM migration.match AS m WHERE m.id = $1
LIMIT 1
