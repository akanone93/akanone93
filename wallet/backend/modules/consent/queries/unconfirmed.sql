-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text FROM consent.request AS r
WHERE r.state = 'received' AND r.received_at <= clock_timestamp() - $1::bigint * interval '1 millisecond'
ORDER BY r.received_at LIMIT $2
