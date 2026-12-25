-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.compensation
SET state = 'approved', approved_by = $2, movement_id = $3
WHERE complaint_id = $1 AND state = 'asked'
