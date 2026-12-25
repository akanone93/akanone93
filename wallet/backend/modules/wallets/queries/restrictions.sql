-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, wallet_id, source, side, amount, collected, reason_code, reason_class, order_ref,
(extract(epoch FROM starts_at) * 1000)::bigint, (extract(epoch FROM ends_at) * 1000)::bigint,
review_on::text, CASE WHEN state = 'lifted' THEN 'lifted' WHEN ends_at <= clock_timestamp() THEN 'ended' ELSE 'active' END,
set_by FROM wallet.restriction WHERE wallet_id = $1 AND state = 'active' ORDER BY starts_at, id LIMIT 100
