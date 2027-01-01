-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program SET executions = executions + 1
WHERE mandate_id = $1 AND state = 'active' RETURNING executions
