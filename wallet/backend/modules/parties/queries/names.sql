-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.party_id, n.script, n.given, n.family FROM party.name AS n
WHERE n.party_id = ANY ($1) ORDER BY n.party_id, n.script LIMIT 200
