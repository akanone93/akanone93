-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.decision (id, kind, subject, party, decision, reason_code, record)
VALUES ($1, $2, $3, $4, $5, $6, $7)
