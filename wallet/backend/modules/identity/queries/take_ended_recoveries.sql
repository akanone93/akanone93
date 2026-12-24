-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET told = true
WHERE ended_xid = pg_current_xact_id() AND NOT told
RETURNING id, party_id, kind, state, end_reason
