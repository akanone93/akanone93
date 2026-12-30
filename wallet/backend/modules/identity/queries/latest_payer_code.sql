-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT approval_id FROM identity.payer_code WHERE party_id = $1
ORDER BY created_at DESC, approval_id DESC LIMIT 1
