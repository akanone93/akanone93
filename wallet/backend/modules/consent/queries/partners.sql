-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('receiver', r.receiver, 'recordId', r.id,
    'scope', to_jsonb(r.scope), 'since', consent.instant(r.given_at),
    'lastUsedAt', consent.instant(r.last_used_at)))::text, r.id
FROM consent.record AS r
WHERE r.party_id = $1 AND r.state = 'given' AND r.purpose = 'partner_share'
    AND (r.expires_at IS NULL OR r.expires_at > clock_timestamp())
    AND ($2::text IS NULL OR r.id > $2)
ORDER BY r.id LIMIT $3
