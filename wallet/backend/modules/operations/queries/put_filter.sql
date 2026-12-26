-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO operations.filter (id, owner, name, page, codes)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (owner, name) WHERE NOT ended
DO UPDATE SET page = excluded.page, codes = excluded.codes, cause_id = excluded.cause_id
