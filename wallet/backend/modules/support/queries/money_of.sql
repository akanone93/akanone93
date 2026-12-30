-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.act, m.state, m.amount, m.asked_by, m.movement_id FROM support.dispute_money AS m
WHERE m.dispute_id = $1 ORDER BY m.round, m.act LIMIT 20
