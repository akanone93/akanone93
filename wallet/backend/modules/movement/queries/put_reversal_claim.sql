-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO movement.reversal_claim (movement_id, original_id, amount) VALUES ($1, $2, $3)
ON CONFLICT DO NOTHING
