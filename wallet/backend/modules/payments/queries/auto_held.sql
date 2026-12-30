-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.mandate_id, a.approval_id, a.source_kind, a.source_id, a.amount_limit
FROM payment.auto_pay a WHERE a.saved_id = $1 AND a.party_id = $2 AND a.state <> 'cancelled'
LIMIT 1
