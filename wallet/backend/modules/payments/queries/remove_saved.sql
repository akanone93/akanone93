-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.saved_biller SET removed = true
WHERE id = $1 AND party_id = $2 AND NOT removed
