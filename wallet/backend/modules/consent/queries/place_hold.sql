-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.hold (id, subject_ref, categories, all_categories, reason, placed_by, review_on)
VALUES ($1, $2, $3, $4, $5, $6, $7::text::date)
