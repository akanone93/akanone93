-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', a.id, 'kind', a.kind, 'state', a.state, 'channel', a.channel,
    'masked', a.phone_masked, 'reason', a.reason, 'created', (extract(epoch FROM a.created_at) * 1000)::bigint,
    'due', (extract(epoch FROM a.review_due_at) * 1000)::bigint)::text
FROM onboarding.application AS a
WHERE a.state = coalesce($1, a.state) AND a.kind = coalesce($2, a.kind)
  AND a.channel = coalesce($3, a.channel) AND a.id > $4
  AND ($5::bigint IS NULL OR a.review_due_at <= to_timestamp($5 / 1000.0))
ORDER BY a.id LIMIT $6
