-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.emergency_id, s.step, s.outcome, s.at FROM staff.emergency_step AS s
WHERE s.emergency_id = ANY ($1) ORDER BY s.emergency_id, s.at, s.step
LIMIT 400
