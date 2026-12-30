-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT place, available FROM movement.owed_payers($1, $2, $3, $4) ORDER BY rank LIMIT 10
