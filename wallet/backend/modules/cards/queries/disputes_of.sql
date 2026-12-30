-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.state, d.credit FROM cards.dispute AS d
WHERE d.card_id = $1 AND d.movement_id = $2 LIMIT 50
