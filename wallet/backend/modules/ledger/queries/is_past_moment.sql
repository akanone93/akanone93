-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT timestamptz 'epoch' + $1::bigint * interval '1 millisecond'
    BETWEEN statement_timestamp() - interval '13 months' AND statement_timestamp() LIMIT 1
