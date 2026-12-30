-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'ended', ended_why = 'loosened'
WHERE relation_id IN (SELECT relation_id FROM trust.trusted_person
    WHERE state = 'leaving' AND ends_at <= transaction_timestamp() ORDER BY ends_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING relation_id, party_id, trusted_party_id
