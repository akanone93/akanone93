-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id FROM identity.external_link WHERE issuer = $1 AND subject_hash = $2
LIMIT 1
