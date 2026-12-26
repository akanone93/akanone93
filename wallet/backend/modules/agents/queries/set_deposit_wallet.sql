-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET deposit_wallet_id = $2 WHERE row_id = $1 AND deposit_wallet_id IS NULL
