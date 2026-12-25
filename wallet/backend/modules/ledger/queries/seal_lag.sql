-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM ledger.unsealed AS u
        WHERE u.posted_at < now() - interval '15 minutes'),
    EXISTS (SELECT FROM ledger.root AS r
        WHERE r.handed_at IS NULL AND r.made_at < now() - interval '15 minutes') LIMIT 1
