-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.suitability_check (agent_row, check_code, passed, staff_id) VALUES ($1, $2, $3, $4)
