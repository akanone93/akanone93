-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT name FROM config.feature_state WHERE emergency_off ORDER BY name LIMIT 1000
