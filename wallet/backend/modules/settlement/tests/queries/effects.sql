-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT ((SELECT count(*) FROM settlement.batch WHERE state <> 'open')
    + (SELECT count(*) FROM settlement.payout)
    + (SELECT count(*) FROM settlement.payout_account)
    + (SELECT count(*) FROM settlement.request)
    + (SELECT count(*) FROM settlement.kit_outbox))::bigint
