-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.payout_id::text, p.agent_id, p.currency, p.amount_minor
FROM agents.commission_payout AS p WHERE p.movement_id IS NULL
ORDER BY p.payout_id LIMIT $1
