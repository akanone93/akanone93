// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package auth

// The permissions of Phase 17, Full USSD (plan §2.4, ADR-0123). Each is in
// the catalogue, permissions.json; see rbac_p9.go.
const (
	// SMSTemplatesManage sets an app's SMS sender and switches templates off
	// (CHN-027).
	SMSTemplatesManage Permission = "sms.templates.manage"
	// USSDAdaptersManage configures gateway adapters and switches the provider
	// of a short code (USSD-010).
	USSDAdaptersManage Permission = "ussd.adapters.manage"
	// USSDDebug follows the sessions of allowlisted test numbers (USSD-038).
	USSDDebug Permission = "ussd.debug"
	// USSDExceptionsRequest requests or revokes an exception to the security
	// profile; approving one needs approvals.decide (USSD-026).
	USSDExceptionsRequest Permission = "ussd.exceptions.request"
	// USSDManage changes an app's USSD settings, delegates, menus and store
	// mode (USSD-014, USSD-020, CHN-015).
	USSDManage Permission = "ussd.manage"
	// USSDPushManage switches the uses of USSD push (USSD-029).
	USSDPushManage Permission = "ussd.push.manage"
	// USSDRuntimesManage enrols, rotates and revokes server runtimes; the call
	// also needs an installation administrator (USSD-031).
	USSDRuntimesManage Permission = "ussd.runtimes.manage"
	// USSDSessionsEnd ends the running sessions of a person; the application of
	// an institution has it (USSD-020).
	USSDSessionsEnd Permission = "ussd.sessions.end"
	// USSDShortCodesManage registers short codes and changes their routes
	// (USSD-012, USSD-013).
	USSDShortCodesManage Permission = "ussd.shortcodes.manage"
	// USSDSimulate runs an app in the USSD simulator (USSD-003).
	USSDSimulate Permission = "ussd.simulate"
	// USSDView reads the USSD configuration and usage.
	USSDView Permission = "ussd.view"
)
