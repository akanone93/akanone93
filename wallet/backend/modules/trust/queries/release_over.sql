-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.kept_amount SET check_at = transaction_timestamp() + interval '1 minute'
WHERE movement_id IN (SELECT movement_id FROM trust.kept_amount
    WHERE state IN ('asked', 'kept') AND check_at <= transaction_timestamp()
    ORDER BY check_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING report_id, movement_id
