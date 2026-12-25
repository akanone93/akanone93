-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The currencies of a counterparty, in the order in which their rows are locked.
SELECT c.currency FROM settlement.counterparty c WHERE c.counterparty = $1
ORDER BY c.currency LIMIT 50
