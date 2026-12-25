-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.match (id, run_id, generation, step, line, candidates, attributes, state, party_id, decided_by)
SELECT x.id, $1, $2, x.step, x.line, x.candidates, x.attributes, x.state, x.party_id, x.decided_by
FROM jsonb_to_recordset($3::text::jsonb) AS x (id uuid, step smallint, line integer, candidates text,
    attributes text, state text, party_id text, decided_by text)
