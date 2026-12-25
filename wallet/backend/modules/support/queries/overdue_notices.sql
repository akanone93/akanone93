-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.id FROM support.service_notice AS n
WHERE n.state = 'published' AND n.alerted_at IS NULL
    AND n.expected_until <= transaction_timestamp()
ORDER BY n.from_at LIMIT 100
