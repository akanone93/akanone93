-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_notice SET state = 'over', ended_by = $2, ended_at = transaction_timestamp()
WHERE id = $1 AND state <> 'over'
