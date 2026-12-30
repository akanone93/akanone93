-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.row_id, a.party_id, a.state FROM agents.agent AS a WHERE a.application_id = $1
LIMIT 1
