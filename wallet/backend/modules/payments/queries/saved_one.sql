-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.biller_id, s.reference_masked, s.nickname_ref, s.reminders
FROM payment.saved_biller s
WHERE s.party_id = $1 AND s.biller_id = $2 AND s.reference_hash = $3 AND NOT s.removed
LIMIT 1
