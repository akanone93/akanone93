-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.dispute_money (dispute_id, act, round, amount, asked_by)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING
