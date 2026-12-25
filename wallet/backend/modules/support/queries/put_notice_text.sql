-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.notice_text (notice_id, language, body)
VALUES ($1, $2, $3)
ON CONFLICT (notice_id, language) DO UPDATE SET body = EXCLUDED.body
