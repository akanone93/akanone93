-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.pending_phone SET face_proof = $2 WHERE session_id = $1 AND face_proof IS NULL
