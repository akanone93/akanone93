-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Adds a job, or gives no row if there is one with this name and key.
INSERT INTO {module}.kit_jobs (name, key, content, trace, due_at) VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (name, key) DO NOTHING
RETURNING id
