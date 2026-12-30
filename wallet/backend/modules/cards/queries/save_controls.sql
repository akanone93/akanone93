-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.control AS c (card_id, limit_payment, limit_day, limit_month, settings, version)
VALUES ($1, $2, $3, $4, $5, 1)
ON CONFLICT (card_id) DO UPDATE SET limit_payment = $2, limit_day = $3, limit_month = $4,
    settings = $5, version = c.version + 1
