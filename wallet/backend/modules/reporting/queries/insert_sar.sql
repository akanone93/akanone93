-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.sar (id, case_id, year, counter, number, parties, due_at, content,
    sha256, preparer, reason, prepared_at, state)
VALUES ($1, $2, $3, $4, $5, $6, timestamptz 'epoch' + $7::bigint * interval '1 millisecond',
    $8, $9, $10, $11, timestamptz 'epoch' + $12::bigint * interval '1 millisecond', 'prepared')
ON CONFLICT (case_id) DO NOTHING
