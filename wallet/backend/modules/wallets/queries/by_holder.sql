-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id FROM wallet.holder AS h JOIN wallet.wallet AS w ON w.id = h.wallet_id
WHERE h.party_id = $1 AND h.state IN ('active', 'asked') AND ($2::text IS NULL OR w.kind = $2) AND ($3::text IS NULL OR w.currency = $3)
AND ($4::text IS NULL OR $4 = CASE WHEN w.state = 'active' AND EXISTS (SELECT FROM wallet.restriction AS r
WHERE r.wallet_id = w.id AND r.state = 'active' AND r.side <> 'amount' AND r.starts_at <= clock_timestamp()
AND (r.ends_at IS NULL OR r.ends_at > clock_timestamp())) THEN 'restricted' ELSE w.state END)
AND ($5::uuid IS NULL OR (w.opened_at, w.id) > (SELECT x.opened_at, x.id FROM wallet.wallet AS x WHERE x.id = $5))
ORDER BY w.opened_at, w.id LIMIT $6
