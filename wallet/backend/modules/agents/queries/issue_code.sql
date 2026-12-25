-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.outlet_code (code_id, outlet_id) VALUES ($1, $2) RETURNING agents.moment(issued_at)
