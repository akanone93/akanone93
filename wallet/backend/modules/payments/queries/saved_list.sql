-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.biller_id, s.reference_masked, s.nickname_ref, s.reminders
FROM payment.saved_biller s
WHERE s.party_id = $1 AND NOT s.removed
ORDER BY s.created_at DESC, s.id LIMIT 500
