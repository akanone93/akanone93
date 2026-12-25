-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.alert_wave, o.alert_code FROM migration.rollout AS o WHERE o.alert_code IS NOT NULL LIMIT 1
