-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.part (run_id, attempt, position, reference, sha256, stored_at)
VALUES ($1, $2, $3, $4, $5, $6)
