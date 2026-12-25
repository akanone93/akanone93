-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_pay SET state = $2,
    failures = CASE WHEN $2 = 'active' THEN 0 ELSE failures END,
    looked_on = NULL
WHERE id = $1 AND state <> 'cancelled' AND state <> $2
