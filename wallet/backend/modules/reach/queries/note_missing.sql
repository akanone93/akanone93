-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.missing_text (text_key, language) VALUES ($1, $2)
ON CONFLICT (day, text_key) DO NOTHING RETURNING day::text
