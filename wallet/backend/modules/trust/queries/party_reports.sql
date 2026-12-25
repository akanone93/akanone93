-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM trust.fraud_report WHERE party_id = $1 AND number < $2
ORDER BY number DESC LIMIT 21
