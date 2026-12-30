-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule_run SET quote_id = $3
WHERE schedule_id = $1 AND number = $2 AND attempt = $4 AND state = 'submitted'
    AND quote_id IS NULL
