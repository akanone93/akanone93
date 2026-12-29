-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.id, t.language, t.title, t.body
FROM trust.fraud_notice AS n JOIN trust.notice_text AS t ON t.notice_id = n.id
WHERE n.state = 'active' AND n.until_at > transaction_timestamp()
    AND n.starts_at <= transaction_timestamp() AND n.warnings && $1
ORDER BY n.id, t.language LIMIT 100
