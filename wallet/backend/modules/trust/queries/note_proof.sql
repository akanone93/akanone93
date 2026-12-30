-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.proof_given (party_id, kind, approval_id, content, request, device_id, session_id)
VALUES ($1, $2, $3, $4, $5, $6, $7)
RETURNING id
