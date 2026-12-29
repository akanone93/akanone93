-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule_run SET state = 'submitted', attempted_minute = $4, movement_type = $5
WHERE schedule_id = $1 AND number = $2 AND attempt = $3 AND state IN ('due', 'waiting_retry')
    AND EXISTS (SELECT 1 FROM transfer.schedule s
        WHERE s.id = $1 AND s.state = 'active' AND s.mandate_active)
