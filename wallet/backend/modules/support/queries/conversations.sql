-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.owner, c.party_id, c.state, c.channel, c.language, c.team, c.assignee, c.context, c.created_at, c.etag, c.external_ref, (c.solved_at IS NULL OR c.solved_at > transaction_timestamp() - make_interval(secs => $2::bigint))
FROM support.conversation AS c WHERE c.id = ANY ($1) ORDER BY c.id DESC LIMIT 31
