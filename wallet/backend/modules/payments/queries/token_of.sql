-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.party_id, p.state, p.returns_token, t.state, t.sealed, t.units, t.unit, t.deductions
FROM payment.purchase p LEFT JOIN payment.token t ON t.purchase_id = p.id
WHERE p.id = $1
LIMIT 1
