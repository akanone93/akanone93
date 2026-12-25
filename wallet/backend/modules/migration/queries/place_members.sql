-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.member AS m (party_id, region, slot, cohort)
SELECT x.party, x.region, x.slot, x.cohort
FROM jsonb_to_recordset($1::text::jsonb) AS x (party text, region text, slot integer, cohort text)
ON CONFLICT (party_id) DO UPDATE SET cohort = excluded.cohort WHERE m.cohort <> excluded.cohort
