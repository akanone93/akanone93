-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id FROM support.desk_entry AS e
WHERE e.delivered_at IS NULL AND e.alerted_at IS NULL
    AND e.queued_at <= transaction_timestamp() - make_interval(secs => $1::bigint)
ORDER BY e.queued_at LIMIT 100
