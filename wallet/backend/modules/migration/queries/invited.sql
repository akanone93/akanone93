-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.invited_wave IS NOT NULL FROM migration.member AS m WHERE m.party_id = $1 LIMIT 1
