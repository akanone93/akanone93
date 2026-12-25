-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT report_id, movement_id, state, approval_id, content, request, device_id, session_id,
    wallet_id
FROM trust.kept_amount WHERE report_id = ANY($1) ORDER BY report_id, movement_id
LIMIT 1000
