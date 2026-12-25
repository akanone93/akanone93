-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.state FROM agents.agent AS a WHERE a.row_id = $1 ORDER BY 1 FOR UPDATE
