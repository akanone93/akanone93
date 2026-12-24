-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.request AS r (caller, operation, key, content, answer, taken_ms)
VALUES ($1, $2, $3, sha256(convert_to($4, 'UTF8')), $5,
    (extract(epoch FROM clock_timestamp()) * 1000)::bigint)
ON CONFLICT (caller, operation, key) DO UPDATE SET answer = coalesce(r.answer, excluded.answer)
