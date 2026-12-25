-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(r.calls), 0)::bigint, coalesce(sum(r.errors), 0)::bigint,
    coalesce(sum(r.complaints), 0)::bigint
FROM market.health_report AS r JOIN market.mini_app AS a ON a.id = r.mini_app_id
WHERE r.mini_app_id = $1
    AND r.received_at > transaction_timestamp() - make_interval(secs => $2::bigint)
    AND r.received_at > coalesce(a.resumed_at, '-infinity'::timestamptz)
LIMIT 1
