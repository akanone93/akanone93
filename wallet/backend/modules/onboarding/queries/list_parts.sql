-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.position, p.head, p.content FROM onboarding.upload_part AS p
WHERE p.application_id = $1 AND p.step = $2 AND p.content IS NOT NULL ORDER BY p.position
LIMIT 300
