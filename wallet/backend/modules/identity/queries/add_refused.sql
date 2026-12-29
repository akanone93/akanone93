-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.approval_refused (party_id, operation, reason, request)
VALUES ($1, $2, $3, $4)
