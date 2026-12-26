-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.errand_id, e.kind, e.subject, e.party FROM agents.errand AS e
WHERE e.done_at IS NULL AND e.due_at <= $1
ORDER BY e.due_at, e.errand_id
LIMIT $2
