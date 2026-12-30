-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.returns (return_id, movement_id, amount) VALUES ($1, $2, $3)
ON CONFLICT (return_id) DO NOTHING
