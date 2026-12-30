-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.call AS c SET confirmation = $3, approval_id = $4
WHERE c.confirmation_id = $1 AND c.party_id = $2 AND c.confirmation = 'asked'
    AND c.confirm_until > transaction_timestamp()
