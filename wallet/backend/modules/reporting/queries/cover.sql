-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.data_set AS s (code, as_of, rebuilt_at)
VALUES ($1, timestamptz 'epoch' + $2::bigint * interval '1 millisecond',
    CASE WHEN $3 THEN timestamptz 'epoch' + $2::bigint * interval '1 millisecond' END)
ON CONFLICT (code) DO UPDATE SET as_of = greatest(s.as_of, excluded.as_of),
    rebuilt_at = coalesce(excluded.rebuilt_at, s.rebuilt_at)
