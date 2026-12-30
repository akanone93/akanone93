-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT currency, booked, held, available, hold_id, amount, reason_code, expires_ms
FROM wallet.state_of($1)
LIMIT 1000
