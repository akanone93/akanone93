-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.incident (id, found_at, categories, persons_count, description, measures,
    class, filter, authority_deadline_at, steps_known)
VALUES ($1, $2::timestamptz, $3, $4, $5, $6, $7, $8, $2::timestamptz + $9::bigint * interval '1 millisecond', $10)
