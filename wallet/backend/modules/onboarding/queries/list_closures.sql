-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', c.id, 'party', c.party_id, 'initiator', c.initiator,
    'reason', c.reason_class, 'state', c.state,
    'effective', (extract(epoch FROM c.effective_at) * 1000)::bigint,
    'due', c.effective_at <= transaction_timestamp(), 'restricted', c.restricted,
    'held', c.held, 'finished', c.finished, 'version', c.version,
    'age', (extract(epoch FROM transaction_timestamp() - c.restrict_asked_at) * 1000)::bigint,
    'history', (extract(epoch FROM c.history_until) * 1000)::bigint)::text
FROM onboarding.closure AS c
WHERE c.state = coalesce($1, c.state) AND c.initiator = coalesce($2, c.initiator) AND c.id > $3
  AND ($4::bigint IS NULL OR c.effective_at <= to_timestamp($4 / 1000.0))
ORDER BY c.id LIMIT $5
