-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT kind, code, amount FROM wallet.pack_shared($1, $2::text::date) ORDER BY kind, code LIMIT 100
