-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id, w.kind, w.purpose, w.owner_ref, w.currency, w.number, w.state, w.signing,
(extract(epoch FROM w.opened_at) * 1000)::bigint, (extract(epoch FROM w.activated_at) * 1000)::bigint,
(extract(epoch FROM w.closed_at) * 1000)::bigint, w.etag,
coalesce(bool_or(r.side IN ('outgoing', 'both')), false),
coalesce(bool_or(r.side IN ('incoming', 'both')), false),
(SELECT a.dormant_on::text FROM wallet.activity AS a WHERE a.wallet_id = w.id)
FROM wallet.wallet AS w LEFT JOIN wallet.restriction AS r ON r.wallet_id = w.id AND r.state = 'active'
AND r.starts_at <= clock_timestamp() AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp())
WHERE w.id = ANY ($1) GROUP BY w.id ORDER BY w.opened_at, w.id
LIMIT 100
