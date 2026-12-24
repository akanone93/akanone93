-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.in_force FROM party.matching_consent AS c WHERE c.party_id = $1
LIMIT 1
