-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.guardian_question (approval_id, child_id, phone_key)
VALUES ($1, $2, $3)
