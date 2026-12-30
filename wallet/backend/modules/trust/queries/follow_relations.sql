-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.trusted_person (party_id, trusted_party_id, above_minor, currency, also,
    state, active_at, serves_most, follows)
SELECT party_id, trusted_party_id, next_above, currency, next_also, 'active', transaction_timestamp(),
    serves_most, relation_id
FROM trust.trusted_person WHERE relation_id = ANY($1) AND next_above IS NOT NULL
RETURNING relation_id, party_id, trusted_party_id
