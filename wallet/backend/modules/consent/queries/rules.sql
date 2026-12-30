-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.category, r.action,
    consent.instant(clock_timestamp() - r.period_days * interval '1 day')
FROM consent.retention_rule AS r
WHERE r.period_days IS NOT NULL AND r.action IS NOT NULL ORDER BY r.category LIMIT 100
