-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT point FROM trust.put_off WHERE party_id = $1 AND until > transaction_timestamp()
LIMIT 12
