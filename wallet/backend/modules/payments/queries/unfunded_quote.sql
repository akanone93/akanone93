-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run SET attempt = attempt + 1
WHERE id = $1 AND state = 'noticed' AND attempt = $2
