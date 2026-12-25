-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.upload_part SET head = NULL, content = NULL
WHERE application_id = $1 AND step = coalesce($2, step) AND content IS NOT NULL
