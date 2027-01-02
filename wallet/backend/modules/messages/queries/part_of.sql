-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.party_id, p.reference, p.stored, p.removed FROM message.personal_part AS p
WHERE p.request_id = $1 LIMIT 1
