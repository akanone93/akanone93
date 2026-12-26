-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.training_attempt (party_id, course_version, score, passed) VALUES ($1, $2, $3, $4)
