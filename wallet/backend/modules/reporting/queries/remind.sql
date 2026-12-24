-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET reminded = true
WHERE NOT reminded AND state <> 'submitted'
    AND remind_at <= timestamptz 'epoch' + $1::bigint * interval '1 millisecond'
RETURNING obligation_code
