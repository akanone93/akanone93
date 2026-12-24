-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (v.step) v.id, v.step, v.kind, v.result
FROM onboarding.verification AS v WHERE v.application_id = $1
ORDER BY v.step, v.requested_at DESC, v.id DESC
LIMIT 300
