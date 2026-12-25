-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.party, p.stopped, p.trusted, p.trusted_above, p.trusted_also, p.first_payment, p.wait_seconds
FROM risk.protection AS p WHERE p.party = ANY($1) ORDER BY p.party LIMIT 1100
