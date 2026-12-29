-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT max(period_end) FROM risk.monitor_run WHERE grain = $1 AND done),
    CASE $1 WHEN 'hourly' THEN (SELECT min(noted_at) FROM risk.completed WHERE hourly_at IS NULL)
        ELSE (SELECT min(noted_at) FROM risk.completed WHERE daily_at IS NULL) END,
    transaction_timestamp()
LIMIT 1
