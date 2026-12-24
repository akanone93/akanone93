-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.run SET data_as_of = timestamptz 'epoch' + $3::bigint * interval '1 millisecond'
WHERE id = $1 AND state = 'running' AND attempts = $2 AND data_as_of IS NULL
