-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.errand SET done_at = $2 WHERE errand_id = $1 AND done_at IS NULL
