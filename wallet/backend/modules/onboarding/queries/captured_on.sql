-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM onboarding.application AS a
WHERE a.assisted_device = $1 AND (a.assisted_by = $2 OR a.outlet = $3)
LIMIT 1
