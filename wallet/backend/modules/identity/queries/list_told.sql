-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.list_state SET told_at = $1, told_position = $2, n = $3 WHERE one
