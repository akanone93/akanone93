-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'active', active_at = transaction_timestamp(),
    serves_most = $2
WHERE relation_id = $1 AND state = 'invited'
