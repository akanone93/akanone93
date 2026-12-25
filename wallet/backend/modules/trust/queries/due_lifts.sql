-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id FROM trust.protection
WHERE stop_state = 'lifting' AND lift_next_at <= transaction_timestamp()
ORDER BY lift_tries, lift_next_at LIMIT $1
