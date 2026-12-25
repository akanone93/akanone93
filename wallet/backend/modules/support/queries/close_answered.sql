-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'closed', step_by = 'system',
    step_reason = 'window'
WHERE state = 'answered'
    AND answered_at <= transaction_timestamp() - make_interval(secs => $1::bigint)
