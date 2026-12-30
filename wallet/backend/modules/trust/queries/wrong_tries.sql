-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM trust.helper_try
WHERE number_mac = $1 AND wrong AND at > transaction_timestamp() - interval '24 hours'
LIMIT 1
