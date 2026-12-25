-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.compensation SET state = 'refused'
WHERE complaint_id = $1 AND state = 'asked'
