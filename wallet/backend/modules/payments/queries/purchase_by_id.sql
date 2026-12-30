-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.kind, p.biller_id, p.target_ref, p.quote_id, p.amount, p.currency, p.state, p.movement_id
FROM payment.purchase p WHERE p.id = $1 AND p.party_id = $2
LIMIT 1
