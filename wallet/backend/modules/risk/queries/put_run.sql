-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.monitor_run AS m (grain, period_end, version, examined, done)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (grain, period_end) DO UPDATE SET examined = m.examined + excluded.examined,
    done = excluded.done
