-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET float_wallet_id = $2 WHERE outlet_id = $1 AND float_wallet_id IS NULL
