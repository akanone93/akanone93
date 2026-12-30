-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.training_passed_at, a.training_due_at FROM agents.agent AS a
WHERE a.party_id = $1 ORDER BY a.row_id DESC LIMIT 1
