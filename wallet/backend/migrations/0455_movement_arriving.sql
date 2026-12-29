-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money received that is decided and not booked, as after a crash (MOV-031, MOV-061).
CREATE INDEX movement_arriving ON movement.movement (created_ms, id)
    WHERE state = 'checking' AND channel = 'network';
