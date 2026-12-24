-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM support.attachment AS a
WHERE a.scan = 'checking' AND a.alerted_at IS NULL
    AND a.completed_at <= transaction_timestamp() - make_interval(secs => $1::bigint)
LIMIT 100
