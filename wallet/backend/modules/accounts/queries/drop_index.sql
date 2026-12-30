-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
DELETE FROM accounts.entry WHERE link = ANY($1)
