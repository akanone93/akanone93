-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET state = 'given_back', returned_by = 'customer',
    return_movement_id = $2
WHERE id = $1 AND state = 'executed' AND claimed_on IS NOT NULL
