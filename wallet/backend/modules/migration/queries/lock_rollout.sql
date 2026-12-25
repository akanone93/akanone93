-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.halted FROM migration.rollout AS o WHERE o.row_id = ANY ($1) ORDER BY o.row_id FOR UPDATE
