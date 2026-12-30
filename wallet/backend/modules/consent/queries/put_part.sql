-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.part SET state = $3, part_ref = $4, ref_hash = $5
WHERE request_id = $1::text::uuid AND module = $2 AND state <> 'delivered'
