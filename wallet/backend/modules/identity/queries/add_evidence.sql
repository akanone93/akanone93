-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.evidence (approval_id, operation, action_key, movement_id, methods,
    level, evidence_hash, person_copy, watch_copy, open_for)
VALUES ($1, $2, $3::text::uuid, $4, $5, $6, $7, $8, $9, $4)
