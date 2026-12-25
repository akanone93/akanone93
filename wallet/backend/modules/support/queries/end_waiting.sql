-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'checking', waiting_since = NULL,
    step_by = 'system', step_reason = 'no_reply'
WHERE state = 'waiting_customer'
    AND waiting_since <= transaction_timestamp() - make_interval(secs => $1::bigint)
