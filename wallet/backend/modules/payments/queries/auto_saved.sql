-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.biller_id, s.reference_ref, s.reference_hash FROM payment.saved_biller s
WHERE s.id = $1 AND s.party_id = $2 AND NOT s.removed
LIMIT 1
