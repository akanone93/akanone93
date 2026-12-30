-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*), transaction_timestamp() FROM trust.fraud_notice
WHERE state <> 'over' AND until_at > transaction_timestamp()
LIMIT 1
