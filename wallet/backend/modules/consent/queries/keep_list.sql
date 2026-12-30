-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.category, r.minimum_days > 0 FROM consent.retention_rule AS r
WHERE consent.rules_complete() ORDER BY r.category LIMIT 100
