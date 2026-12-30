-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('id', d.id, 'kind', d.kind, 'party', d.party_id, 'account', d.account_id, 'movement_id', d.movement_id, 'language', d.language, 'format', d.format, 'content', d.content, 'token', encode(d.token_sealed, 'hex'), 'short_code', d.short_code, 'created_at', (extract(epoch FROM d.created_at) * 1000)::bigint)::text FROM accounts.document AS d WHERE d.short_code = $1 LIMIT 1000
