-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.public_key, p.ask_above, p.shops
FROM movement.mandate_program AS p WHERE p.mandate_id = $1
LIMIT 1
