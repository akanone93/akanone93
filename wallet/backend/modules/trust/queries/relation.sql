-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT relation_id, party_id, trusted_party_id, above_minor, currency, also, state, ends_at,
    scope_held, released_at IS NOT NULL, state = 'invited' AND invited_at <= transaction_timestamp() - interval '7 days'
FROM trust.trusted_person WHERE relation_id = $1
LIMIT 1
