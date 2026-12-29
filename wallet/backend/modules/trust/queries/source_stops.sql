-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM trust.unsigned_stop
WHERE source_mac = $1 AND at > transaction_timestamp() - interval '1 hour'
LIMIT 1
