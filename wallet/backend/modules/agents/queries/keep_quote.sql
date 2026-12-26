-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.float_quote (quote_id, outlet_id) VALUES ($1, $2) ON CONFLICT DO NOTHING
