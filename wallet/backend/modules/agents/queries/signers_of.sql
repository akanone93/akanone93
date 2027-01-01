-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.contract_approved_by FROM agents.agent AS a
WHERE a.row_id = $1
LIMIT 1
