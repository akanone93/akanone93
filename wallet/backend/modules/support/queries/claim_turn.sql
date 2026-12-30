-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assistant_due = NULL, assistant_asked_at = NULL
WHERE c.id = $1 AND c.assistant AND c.last_seq = $2 AND c.state = 'waiting_staff'
    AND c.assistant_asked_at > transaction_timestamp() - make_interval(secs => $3::bigint)
