-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.confirmation_id FROM support.call AS c
WHERE c.party_id = $1 AND c.open_until > transaction_timestamp() AND c.confirmation = 'asked'
    AND c.confirm_until > transaction_timestamp()
ORDER BY c.confirm_until DESC LIMIT 1
