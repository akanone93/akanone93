-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule_run SET movement_id = $3, claimed_until = NULL
WHERE schedule_id = $1 AND number = $2 AND state = 'submitted'
    AND (movement_id IS NULL OR movement_id = $3)
