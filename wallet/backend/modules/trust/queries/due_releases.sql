-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET scope_held = false
WHERE relation_id IN (SELECT relation_id FROM trust.trusted_person
    WHERE scope_held AND released_at <= transaction_timestamp() ORDER BY released_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING relation_id, party_id, trusted_party_id
