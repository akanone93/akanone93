-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Whether a schedule has asked for this period before; whatever became of it.
SELECT EXISTS (SELECT FROM report.run AS r
    WHERE r.family = $1 AND starts_with(r.requested_by, 'sch_'))
LIMIT 1
