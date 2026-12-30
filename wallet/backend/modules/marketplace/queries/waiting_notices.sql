-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.partner_id, n.kind, n.subject, n.word,
    n.since + make_interval(secs => ($1::bigint)::integer) < transaction_timestamp()
FROM market.notice AS n WHERE n.state = 'waiting' ORDER BY n.since LIMIT $2
