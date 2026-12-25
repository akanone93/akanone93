-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT count(*) > 0 FROM transfer.schedule_approval WHERE approval_id = $1
LIMIT 1
