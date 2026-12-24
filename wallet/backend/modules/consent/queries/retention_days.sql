-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.category, r.period_days FROM consent.retention_rule AS r
WHERE r.period_days IS NOT NULL ORDER BY r.category LIMIT 100
