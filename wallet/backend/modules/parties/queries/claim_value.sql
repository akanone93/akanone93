-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.value FROM party.number_claim AS n
WHERE n.holder_id = $1 AND n.claimant_id = $2 AND n.state = 'waiting_decision' LIMIT 1
