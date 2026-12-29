-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.kept_amount SET state = 'released'
WHERE report_id = $1 AND movement_id = $2 AND state IN ('asked', 'kept')
RETURNING receiver_id, amount, currency, ends_at
