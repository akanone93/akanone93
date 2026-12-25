-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT session_id, party_id, device_id, number FROM identity.web_sign_in
WHERE approval_id = $1
LIMIT 1
