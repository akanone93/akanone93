-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT count(*) FROM transfer.payee) + (SELECT count(*) FROM transfer.payee WHERE state = 'removed')
    + (SELECT count(*) FROM transfer.name_check) + (SELECT count(*) FROM transfer.prepared)
    + (SELECT count(*) FROM transfer.lookup) + (SELECT count(*) FROM transfer.preference)
