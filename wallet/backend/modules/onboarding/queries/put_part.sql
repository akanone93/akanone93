-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.upload_part (application_id, step, position, head, content)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (application_id, step, position) DO UPDATE SET head = excluded.head, content = excluded.content
