-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assistant = false
WHERE c.assistant_due IS NOT NULL
    AND coalesce(c.assistant_asked_at, c.assistant_due)
        <= transaction_timestamp() - make_interval(secs => $1::bigint)
