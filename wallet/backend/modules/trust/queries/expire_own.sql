-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'ended', ended_why = 'expired'
WHERE party_id = $1 AND state = 'invited' AND invited_at <= transaction_timestamp() - interval '7 days'
RETURNING relation_id, party_id, trusted_party_id
