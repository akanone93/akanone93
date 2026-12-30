-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET complete_to = greatest(complete_to, timestamptz 'epoch' + $3::bigint * interval '1 millisecond') WHERE kind = $1 AND ref = $2 AND status <> 'removed'
