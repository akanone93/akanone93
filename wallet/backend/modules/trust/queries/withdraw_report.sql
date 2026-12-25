-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET state = 'withdrawn', withdrawn_by = $2
WHERE id = $1 AND state = 'open'
