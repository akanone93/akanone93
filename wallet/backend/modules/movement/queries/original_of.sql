-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT original_id, source, currency, got FROM movement.original_of($1, $2) LIMIT 1
