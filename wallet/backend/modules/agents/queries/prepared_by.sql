-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.prepared_by && string_to_array($2, ',') FROM agents.agent AS a WHERE a.row_id = $1
LIMIT 1
