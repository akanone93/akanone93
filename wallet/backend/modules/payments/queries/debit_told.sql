-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET told_coming = told_coming OR $2, told_missing = told_missing OR $3,
    told_end = told_end OR $4 WHERE id = $1
