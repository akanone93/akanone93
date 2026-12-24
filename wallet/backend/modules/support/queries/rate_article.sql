-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.article_feedback (article, version, party_id, language, helped)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (article, version, party_id)
DO UPDATE SET helped = excluded.helped, language = excluded.language
