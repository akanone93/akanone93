-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run r SET looked_at = r.looked_at FROM payment.auto_pay a
WHERE r.id = $1 AND a.id = r.auto_id AND ($2::text IS NULL OR a.party_id = $2)
RETURNING r.state
