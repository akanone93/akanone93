-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.row_id, a.state, a.class_code, a.super_agent_id FROM agents.agent AS a
WHERE a.party_id = $1 ORDER BY a.row_id DESC LIMIT 1
