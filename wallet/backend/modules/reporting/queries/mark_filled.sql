-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.filled AS f (data_set, day, as_of)
VALUES ($1, $2::text::date, timestamptz 'epoch' + $3::bigint * interval '1 millisecond')
ON CONFLICT (data_set, day) DO UPDATE SET as_of = greatest(f.as_of, excluded.as_of)
