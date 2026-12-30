-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.confirmation,
    c.confirm_until <= transaction_timestamp()
FROM support.call AS c WHERE c.confirmation_id = $1 AND c.party_id = $2
LIMIT 1
