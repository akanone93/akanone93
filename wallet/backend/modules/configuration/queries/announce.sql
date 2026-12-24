-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.maintenance
    (id, services, starts_at, ends_at, text_keys, state, changed_by, reason, intent)
VALUES ($1, $2, $3::text::timestamptz, $4::text::timestamptz, $5, $6, $7, $8, $9)
