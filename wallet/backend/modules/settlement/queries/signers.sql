-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.first_signer, b.second_signer FROM settlement.batch b
WHERE b.id = $1 AND b.decided_by = 'staff'
LIMIT 1
