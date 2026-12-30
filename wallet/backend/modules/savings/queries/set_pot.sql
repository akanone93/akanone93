-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE savings.goal SET pot_wallet = $2 WHERE id = $1 AND pot_wallet IS NULL
