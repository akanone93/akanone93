-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT device_id, phone_key, hardware_proof, approval_key, name, model, system, content, face_proof
FROM identity.pending_phone WHERE session_id = $1
LIMIT 1
