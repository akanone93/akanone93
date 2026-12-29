-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.step, d.kind, d.media, d.object_ref FROM onboarding.document AS d
WHERE d.application_id = $1 AND NOT d.deleted ORDER BY d.captured_at, d.id
LIMIT 300
