-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.notice_text (notice_id, language, title, body)
SELECT $1, t.language, t.title, t.body
FROM unnest($2::text[], $3::text[], $4::text[]) AS t (language, title, body)
