-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id FROM payment.saved_biller AS s WHERE s.id = $1
LIMIT 1
