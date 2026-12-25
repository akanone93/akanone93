-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.float_flow (movement_id, outlet_id, at, net_minor) VALUES ($1, $2, $3, $4)
ON CONFLICT (movement_id) DO NOTHING
