-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET state = 'ended', changed_by = $2, changed_second = $3, reason_code = $4
WHERE id = $1 AND state <> 'ended'
