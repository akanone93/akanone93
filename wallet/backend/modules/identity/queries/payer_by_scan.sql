-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id FROM identity.payer_code WHERE scan_hash = $1 LIMIT 1
