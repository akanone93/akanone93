-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run SET state = 'skipped', reason = $2 WHERE id = $1 AND state = 'noticed'
