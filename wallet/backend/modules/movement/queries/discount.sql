-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT discount FROM movement.quote_discount WHERE quote_id = $1 LIMIT 1
