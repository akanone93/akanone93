-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'ended', ended_why = CASE
    WHEN state <> 'invited' THEN 'resigned'
    WHEN party_id = $1 THEN 'withdrawn'
    ELSE 'declined' END
WHERE relation_id IN (
    SELECT relation_id FROM trust.trusted_person WHERE party_id = $1 AND state <> 'ended'
    UNION ALL
    SELECT relation_id FROM trust.trusted_person
    WHERE trusted_party_id = $1 AND state IN ('active', 'leaving')
    UNION ALL
    SELECT relation_id FROM trust.trusted_person
    WHERE trusted_party_id = $1 AND state = 'invited')
RETURNING relation_id, party_id, trusted_party_id
