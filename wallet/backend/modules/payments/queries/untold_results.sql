-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.party_id, p.state FROM payment.purchase p
WHERE p.ussd AND NOT p.result_sent AND p.state IN ('succeeded', 'failed')
ORDER BY p.ended_at LIMIT $1
