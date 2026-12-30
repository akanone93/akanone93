-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.list_entry SET state = $2, confirmed_by = coalesce($3, confirmed_by) WHERE id = $1
