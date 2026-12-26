-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.deposit_wallet_id, a.deposit_minor, a.deposit_currency FROM agents.agent AS a
WHERE a.row_id = $1
LIMIT 1
