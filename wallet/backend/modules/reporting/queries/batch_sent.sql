-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.warehouse_batch SET state = 'delivered', receipt_ref = $4,
    attempts = attempts + 1
WHERE day = $1::text::date AND data_set = $2 AND schema_version = $3 AND state = 'queued'
