-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.rollout SET alert_wave = NULL, alert_code = NULL
WHERE alert_wave = $1 AND alert_code = $2
