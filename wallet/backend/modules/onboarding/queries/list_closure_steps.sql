-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.step, s.key, s.done_at IS NOT NULL FROM onboarding.closure_step AS s
WHERE s.closure_id = $1 ORDER BY s.position LIMIT 6
