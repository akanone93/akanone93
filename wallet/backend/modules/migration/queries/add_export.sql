-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.export (id, run_id, state, due_at)
VALUES ($1, $2, 'started', transaction_timestamp() + make_interval(days => $3))
