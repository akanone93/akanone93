# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""What each plugin reads, and which fields of an answer it shows."""

OUT = {
 'identity.ListDevices': 'devices.id devices.name devices.model devices.lastUsedAt access.pinState passkeys.credentialId passkeys.name asOf',
 'identity.ListSecurityEvents': 'events.kind events.at asOf',
 'identity.ListOpenApprovals': 'questions.approvalId questions.origin.model questions.origin.place questions.expiresAt asOf',
 'identity.GetRecovery': 'recovery.state recovery.waitUntil',
 'party.GetMasked': 'party.phone',
 'party.ListRelations': 'relations.toRef asOf',
 'trust.GetSecurityOverview': 'points.code points.since',
 'account.List': 'totals asOf',
 'movement.List': 'movements.reference movements.state movements.total',
 'identity.StartSignIn': 'sessionId',
 'identity.ScanWebCode': 'approvalId browser place numbers',
 'identity.CreatePayerCode': 'approvalId digits scan expiresAt',
 'identity.ChangePhone': 'takesEffectAt',
 'identity.StartRecovery': 'recovery.approvalId',
}
READS = {'access': {'devices': 'identity.ListDevices', 'questions': 'identity.ListOpenApprovals', 'relations': 'party.ListRelations', 'recovery': 'identity.GetRecovery', 'masked': 'party.GetMasked'},
         'security': {'devices': 'identity.ListDevices', 'events': 'identity.ListSecurityEvents', 'points': 'trust.GetSecurityOverview'},
         'home': {'accounts': 'account.List', 'movements': 'movement.List'}, 'starter': {}}
