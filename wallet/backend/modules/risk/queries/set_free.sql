-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET state = 'free', free_due = true WHERE restriction = $1 AND state <> 'free'
