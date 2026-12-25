-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE savings.goal SET exit_requested_at = NULL, exit_allowed_at = NULL
WHERE id = $1 AND exit_requested_at IS NOT NULL
