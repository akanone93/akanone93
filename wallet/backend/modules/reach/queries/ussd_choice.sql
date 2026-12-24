-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.ussd FROM reach.preference AS p WHERE p.party_id = $1 LIMIT 1
