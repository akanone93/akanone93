-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.job_lease AS l (job, held_until, holder)
VALUES ($1, timestamptz 'epoch' + ($2::bigint + $3::bigint) * interval '1 millisecond', $4)
ON CONFLICT (job) DO UPDATE SET held_until = excluded.held_until, holder = excluded.holder
WHERE l.held_until <= timestamptz 'epoch' + $2::bigint * interval '1 millisecond'
