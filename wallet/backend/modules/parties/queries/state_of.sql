-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.state FROM party.party AS p WHERE p.id = $1 LIMIT 1
