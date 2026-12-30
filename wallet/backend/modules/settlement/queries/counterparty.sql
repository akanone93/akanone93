-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id, c.account_id, c.agreement_id, c.suspended, c.ended_at IS NOT NULL
FROM settlement.counterparty c WHERE c.counterparty = $1 AND c.currency = $2
LIMIT 1
