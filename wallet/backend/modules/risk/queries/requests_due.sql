-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, case_id FROM risk.information_request
WHERE state = 'asked' AND answer_by <= transaction_timestamp() ORDER BY answer_by LIMIT $1
