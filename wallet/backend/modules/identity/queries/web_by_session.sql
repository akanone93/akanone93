-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT thumbprint, party_id, approval_id, number, evidence FROM identity.web_sign_in
WHERE session_id = $1
LIMIT 1
