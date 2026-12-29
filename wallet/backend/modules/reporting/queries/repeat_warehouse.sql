-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.warehouse_batch SET state = 'queued',
    alerted = alerted AND state = 'queued',
    first_try = CASE WHEN state = 'queued' THEN first_try END
WHERE day = $1::text::date AND state IN ('delivered', 'queued')
