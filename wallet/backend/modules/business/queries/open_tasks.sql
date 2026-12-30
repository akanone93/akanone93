-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.id::text, t.kind, t.party_id, a.party_id, t.relation_id, m.rights::text, m.administer
FROM business.task t JOIN business.account a ON a.id = t.account_id
LEFT JOIN business.member m ON m.account_id = t.account_id AND m.party_id = t.party_id
WHERE NOT t.done AND t.due_from <= transaction_timestamp()
ORDER BY t.due_from, t.id LIMIT 100
