// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package plxerr

// registry holds every definition in ascending code order. It is read-only:
// nothing assigns to it after initialisation, and callers receive copies.
var registry = []Definition{
	// Schema and validation: structure.
	{
		UnknownProperty, "UNKNOWN_PROPERTY", SeverityError, "Unknown property",
		"The document contains a property that its schema does not define. Only properties prefixed with `x-` may be added freely; they are preserved and ignored by the compiler (SCH-004).",
		"Remove the property, correct its spelling, or prefix it with `x-` to keep it as an extension.", false,
	},
	{
		MissingProperty, "MISSING_PROPERTY", SeverityError, "Missing required property",
		"A property that the schema requires is absent.",
		"Add the property with a valid value.", false,
	},
	{
		WrongJSONType, "WRONG_JSON_TYPE", SeverityError, "Wrong JSON type",
		"A value has a different JSON type from the one the schema allows, for example a number where a string is expected.",
		"Change the value to the expected type.", false,
	},
	{
		InvalidEnumValue, "INVALID_ENUM_VALUE", SeverityError, "Value not allowed",
		"The value is not one of the values the schema allows.",
		"Use one of the allowed values listed in the message.", false,
	},
	{
		InvalidFormat, "INVALID_FORMAT", SeverityError, "Invalid format",
		"A string does not have the required format, such as a UUIDv7 identifier, a lower-kebab key, a BCP 47 locale or a semantic version.",
		"Correct the string to the documented format.", false,
	},
	{
		OutOfRange, "OUT_OF_RANGE", SeverityError, "Value out of range",
		"A number, a string length or an item count is outside the bounds the schema allows.",
		"Choose a value within the bounds given in the message.", false,
	},
	{
		InvalidStructure, "INVALID_STRUCTURE", SeverityError, "Invalid structure",
		"The value matches none of the forms the schema allows, for example a prop value that is neither a literal nor exactly one of `$expr`, `$token`, `$t` or `$asset` (SCH-011).",
		"Restructure the value into one of the allowed forms.", false,
	},
	{
		InvalidJSON, "INVALID_JSON", SeverityError, "Invalid JSON",
		"The file is not well-formed JSON: a syntax error, a duplicate key in one object, invalid UTF-8 or an unpaired surrogate escape.",
		"Fix the file at the reported position; each key may appear only once per object.", false,
	},
	{
		UnsupportedSchemaVersion, "UNSUPPORTED_SCHEMA_VERSION", SeverityError, "Unsupported schema version",
		"The document's `schemaVersion` is not a released version, or is newer than this compiler understands (SCH-000).",
		"Upgrade the Plux CLI or server, or correct `schemaVersion`.", false,
	},
	{
		MigrationFailed, "MIGRATION_FAILED", SeverityError, "Schema migration failed",
		"The document could not be migrated from its `schemaVersion` to the current version (SCH-043).",
		"Report the document to the Plux maintainers: migrations must accept every valid document of a released version.", false,
	},
	{
		DuplicateID, "DUPLICATE_ID", SeverityError, "Duplicate identifier",
		"Two entities in the project share an identifier. Identifiers are unique and immutable, and every reference uses them (SCH-002).",
		"Give the copied entity a fresh UUIDv7. Inserting a template assigns fresh identifiers automatically (SCH-031).", false,
	},
	{
		InvalidProjectLayout, "INVALID_PROJECT_LAYOUT", SeverityError, "Invalid project layout",
		"A file is not where the project layout expects a document of its kind, its name does not match its key, or a required file is missing (SCH-006).",
		"Move or rename the file as described in the document-model reference.", false,
	},
	{
		RequestTooLarge, "REQUEST_TOO_LARGE", SeverityError, "Request too large",
		"The request body, or a value inside it, is larger than the limit the installation allows. Limits bound every input so that one caller cannot exhaust the server (SEC-104).",
		"Send less in one call, or ask an administrator to raise the limit for this installation.", false,
	},
	{
		RevisionConflict, "REVISION_CONFLICT", SeverityError, "The document changed",
		"The document has been written since the revision this call is based on, so applying the change would overwrite that work (SRV-030).",
		"Read the document again, reapply the change to the current revision, and send it.", false,
	},
	{
		IdempotencyConflict, "IDEMPOTENCY_CONFLICT", SeverityError, "Idempotency key reused",
		"The idempotency key was used before with a different request. A key identifies one request, so that a retry returns the original result rather than acting twice (SRV-005).",
		"Use a new idempotency key for a different request, or repeat the original request unchanged.", false,
	},
	{
		InvalidPageToken, "INVALID_PAGE_TOKEN", SeverityError, "Invalid page token",
		"The page token is not one this server issued, or it belongs to a different filter or ordering. Tokens are integrity-protected and bound to the query they continue (SRV-004).",
		"Start the list again without a page token.", false,
	},

	// Schema and validation: references and semantics.
	{
		DuplicateKey, "DUPLICATE_KEY", SeverityError, "Duplicate key",
		"Two entities with the same parent share a key. Keys are unique within their parent (SCH-002).",
		"Rename one of them.", false,
	},
	{
		UnresolvedReference, "UNRESOLVED_REFERENCE", SeverityError, "Unresolved reference",
		"A reference names an identifier that does not exist in the project: a page, component, action graph, translation key, design token, asset, state entry, data source, collection, function or native route.",
		"Correct the identifier, or create the entity it refers to.", false,
	},
	{
		DuplicateRouteName, "DUPLICATE_ROUTE_NAME", SeverityError, "Duplicate route name",
		"Two pages or native routes use the same route name. Route names are unique across the whole app, because callers address screens by route name only (SCH-025).",
		"Rename one of the routes.", false,
	},
	{
		UnknownWidgetType, "UNKNOWN_WIDGET_TYPE", SeverityError, "Unknown widget type",
		"A node's `type` is neither a registered widget (WGT-001) nor a native slot declared in the native catalogue.",
		"Use a widget from the catalogue, or expose the host widget as a native slot.", false,
	},
	{
		UnknownProp, "UNKNOWN_PROP", SeverityError, "Unknown prop",
		"A node sets a prop that its widget's descriptor does not declare.",
		"Remove the prop or correct its name; the widget reference lists every supported prop.", false,
	},
	{
		PropTypeMismatch, "PROP_TYPE_MISMATCH", SeverityError, "Prop type mismatch",
		"A prop's literal or binding does not have the type its descriptor declares.",
		"Provide a value of the declared type, or convert the binding explicitly.", false,
	},
	{
		MissingRequiredProp, "MISSING_REQUIRED_PROP", SeverityError, "Missing required prop",
		"The widget's descriptor marks a prop as required and the node does not set it.",
		"Set the prop.", false,
	},
	{
		UnknownEvent, "UNKNOWN_EVENT", SeverityError, "Unknown event",
		"A node handles an event that its widget does not emit.",
		"Remove the handler or correct the event name.", false,
	},
	{
		InvalidChildren, "INVALID_CHILDREN", SeverityError, "Invalid children",
		"The node has `children` although its widget takes named slots or no children, or it has more or fewer children than the widget allows.",
		"Use the widget's slots, or adjust the number of children.", false,
	},
	{
		UnknownSlot, "UNKNOWN_SLOT", SeverityError, "Unknown slot",
		"A node fills a slot that its widget does not declare.",
		"Use one of the widget's declared slots.", false,
	},
	{
		MissingRequiredSlot, "MISSING_REQUIRED_SLOT", SeverityError, "Missing required slot",
		"The widget's descriptor requires a slot that the node does not fill.",
		"Fill the slot.", false,
	},
	{
		UnknownAction, "UNKNOWN_ACTION", SeverityError, "Unknown action",
		"An action-graph step uses an action that is neither built in (spec Appendix D) nor a custom action declared in the native catalogue.",
		"Use a catalogued action, or register the custom action in the host app.", false,
	},
	{
		InvalidActionGraph, "INVALID_ACTION_GRAPH", SeverityError, "Invalid action graph",
		"An action graph has a cycle, an edge to a missing step, an unreachable step or no entry step (ACT-001).",
		"Make the graph acyclic, starting at its first step, with every edge naming an existing step.", false,
	},
	{
		ComponentVersionNotFound, "COMPONENT_VERSION_NOT_FOUND", SeverityError, "Component version not found",
		"An instance references a version of a component that the project does not contain (SCH-030).",
		"Reference the component's current version.", false,
	},
	{
		UnknownType, "UNKNOWN_TYPE", SeverityError, "Unknown type",
		"A type expression names a type that is neither built in (SCH-010) nor declared in the app or plugin.",
		"Declare the named type, or correct its name.", false,
	},
	{
		InvalidTypeExpression, "INVALID_TYPE_EXPRESSION", SeverityError, "Invalid type expression",
		"A type expression is not well formed, for example `list<` without a closing bracket.",
		"Write the type as the type grammar describes, e.g. `list<string>`, `map<string,int>` or `decimal?`.", false,
	},
	{
		ValueTypeMismatch, "VALUE_TYPE_MISMATCH", SeverityError, "Value does not match its declared type",
		"A default value, mock value or parameter value does not have its declared type.",
		"Change the value, or the declared type.", false,
	},
	{
		MissingMock, "MISSING_MOCK", SeverityError, "Missing design-time mock",
		"A data source or page parameter has no design-time mock, so Studio and tests cannot render the page without a live backend (SCH-024).",
		"Add a mock value of the declared type.", false,
	},
	{
		RuntimeTooOld, "RUNTIME_TOO_OLD", SeverityError, "Newer than the minimum runtime",
		"A node uses a widget, prop, event or slot introduced after the app's `minRuntimeVersion`, and the app does not allow raising the required features (WGT-004).",
		"Raise `minRuntimeVersion`, avoid the newer member, or allow raising required features in the app document.", false,
	},
	{
		RequiredFeaturesRaised, "REQUIRED_FEATURES_RAISED", SeverityWarning, "Required features raised",
		"The release uses members newer than the app's `minRuntimeVersion`, so the compiler added required features; devices with older runtimes keep their last compatible release (WGT-004).",
		"Check how many installed devices are affected before releasing.", false,
	},
	{
		ConstraintViolation, "CONSTRAINT_VIOLATION", SeverityError, "Prop constraint violated",
		"A literal prop value violates a constraint in its descriptor, such as a minimum, a maximum or a pattern.",
		"Choose a value that meets the constraint given in the message.", false,
	},
	{
		DeprecatedMember, "DEPRECATED_MEMBER", SeverityWarning, "Deprecated widget or prop",
		"The node uses a widget, prop, event or slot that its descriptor marks as deprecated.",
		"Replace it as the deprecation note describes.", false,
	},
	{
		UnknownIcon, "UNKNOWN_ICON", SeverityError, "Unknown icon",
		"An icon names a glyph its set does not have, or computes its name, so the server cannot deliver its glyph in the release's icon font (THM-005).",
		"Use a name from the set's catalogue (docs/reference/icons.md), written literally.", false,
	},
	{
		CustomActionNamedLikeBuiltIn, "CUSTOM_ACTION_NAMED_LIKE_BUILT_IN", SeverityError, "Custom action named like a built-in action",
		"The native catalogue declares a custom action with the name of a built-in action (spec Appendix D). A step of that name always runs the built-in action, so the host's action would be reachable only through callNative (ACT-060).",
		"Rename the custom action in the host app, for example with a prefix of its own, and run plux native scan again.", false,
	},
	{
		FlowCallCycle, "FLOW_CALL_CYCLE", SeverityError, "Flows call each other in a cycle",
		"A callFlow step calls a flow that, through its own callFlow steps, calls the graph back. Action graphs are acyclic across flows too, so a run cannot recurse (ACT-001, ACT-061).",
		"Break the cycle: move the shared steps into a flow that calls neither graph.", false,
	},
	{
		FlowNotExported, "FLOW_NOT_EXPORTED", SeverityError, "Flow private to its plugin",
		"A callFlow step names a flow of another plugin as <plugin>/<flow>, and that flow is not exported. Only exported flows are callable across plugins (ACT-061).",
		"Set exported on the flow in its plugin, or call a flow of the step's own plugin by its key.", false,
	},
	{
		InvalidTrigger, "INVALID_TRIGGER", SeverityError, "Invalid trigger",
		"A trigger names something its owner cannot see — a state entry, a host event or a data source — or two timers share a name (ACT-002).",
		"Name a state entry of the page, the plugin or the app, a host event the app document declares, or a data source in scope; give each timer its own name.", false,
	},
	{
		UndeclaredComponentEvent, "UNDECLARED_COMPONENT_EVENT", SeverityError, "Component event not declared",
		"An emitEvent step names an event its component does not declare, or sends a payload to an event that declares none. A component's events are its contract with its users (SCH-030).",
		"Declare the event in the component's events, with the payload type the step sends, or correct its name.", false,
	},
	{
		EmitEventOutsideComponent, "EMIT_EVENT_OUTSIDE_COMPONENT", SeverityError, "emitEvent outside a component",
		"An emitEvent step is in a graph that does not belong to a component: a page's graph or a flow has no component events to emit.",
		"Emit host events with emitHostEvent, or move the step into a handler of the component.", false,
	},
	{
		InvalidRetryPolicy, "INVALID_RETRY_POLICY", SeverityError, "Invalid retry policy",
		"A step's retry policy cannot work as written: its maxBackoffMs is below its backoffMs, or it retries cancelled errors, which end the run whatever the step declares (ACT-006).",
		"Set maxBackoffMs to at least backoffMs, and remove cancelled from the error kinds it retries.", false,
	},
	{
		UndeclaredDynamicAsset, "UNDECLARED_DYNAMIC_ASSET", SeverityError, "Image asset not declared for expressions",
		"An image source names asset:<key> for a key its plugin does not list in dynamicAssets, or dynamicAssets lists an asset that is not a raster image. Only the listed images are delivered with the plugin and shown for an asset: key; any other shows the image's error state (AST-004).",
		"Add the asset's key to the plugin's dynamicAssets, name a fixed image with {\"$asset\": \"<asset-id>\"}, or list only PNG, JPEG, WebP or GIF assets.", false,
	},
	{
		OptionalParamWithoutDefault, "OPTIONAL_PARAM_WITHOUT_DEFAULT", SeverityWarning, "Optional parameter without a default",
		"A page parameter is optional, its type is not nullable and it has no default: a link without it finds no value the type allows, so the page shows its fallback with PLX-4101 on entry (NAV-007).",
		"Give the parameter a default, mark it required, or make its type nullable (for example string?).", false,
	},
	{
		StateEntryReadOnly, "STATE_ENTRY_READ_ONLY", SeverityError, "State entry written that cannot be",
		"A setState, patchState or resetState step names a computed state entry, whose value is derived from other state and recomputed when it changes (STA-004).",
		"Write the entries the computed entry reads, or declare the entry with a default instead of a computed expression.", false,
	},
	{
		StatePatchNotObject, "STATE_PATCH_NOT_OBJECT", SeverityError, "State patch of a value that is not an object",
		"A patchState step names a state entry whose type is not a declared object type, so it has no fields to merge (STA-002).",
		"Use setState to replace the value, or declare the entry with an object type.", false,
	},
	{
		StatePersistenceNotAllowed, "STATE_PERSISTENCE_NOT_ALLOWED", SeverityError, "Persistence that the entry cannot have",
		"A computed state entry, or a run variable (an action graph's state), declares a persistence other than memory: a computed value is derived again from the state it reads, and a run variable ends with its run (STA-001, STA-003).",
		"Remove the persistence, or persist the entries the computed value reads.", false,
	},
	{
		StateMigrationRequired, "STATE_MIGRATION_REQUIRED", SeverityError, "Stored state changes type without a migration",
		"A session, persisted or secure state entry has another type than in the previous release and declares no migration, so devices could not read the value they stored (STA-040).",
		"Declare a migration on the entry: `from` the previous type with an expression `value` over `previous`, or `reset: true` to start from the default.", false,
	},
	{
		StateMigrationMismatch, "STATE_MIGRATION_MISMATCH", SeverityError, "State migration from a type the previous release did not have",
		"A state entry's migration declares `from` a type other than the entry's type in the previous release, so it would never run on the values devices stored (STA-040).",
		"Set `from` to the entry's type in the previous release, or use `reset: true`.", false,
	},
	{
		StateMigrationInvalid, "STATE_MIGRATION_INVALID", SeverityError, "State migration that can never run",
		"A state entry declares a migration although it is computed or kept only in memory, or its migration says `reset: false`, or migrates `from` the type the entry already has (STA-040).",
		"Remove the migration, or give the entry a session, persisted or secure persistence and its previous type in `from`.", false,
	},
	{
		FormValidatorNotApplicable, "FORM_VALIDATOR_NOT_APPLICABLE", SeverityError, "Validator that does not apply to its field",
		"A form field declares a validator its type cannot have: length on a value that is neither text nor a list, range or decimal precision on a value that is not a number, date range on a value that is not a date or a date-time, or regex, email, phone or IBAN on a value that is not text (STA-020, ADR-0047).",
		"Change the field's type or remove the validator; the forms reference lists the types each validator accepts.", false,
	},
	{
		FormValidatorOptions, "FORM_VALIDATOR_OPTIONS", SeverityError, "Invalid validator options",
		"A validator lacks an option its kind needs, carries one its kind does not take, or has bounds that cannot hold: a regex without a pattern, a length, range or date range without min or max, a min above its max, a decimal precision without maxScale or maxIntegerDigits, a custom validator without a rule, or an asynchronous one without a graph (STA-020).",
		"Give the validator exactly the options of its kind, as the forms reference lists them.", false,
	},
	{
		FormPatternInvalid, "FORM_PATTERN_INVALID", SeverityError, "Invalid validator pattern",
		"A regex validator's pattern is not in the pxl.regex.v1 subset of RE2 or exceeds pxl.regexPatternLength, pxl.regexProgramSize or pxl.regexRepeat; patterns are checked at publish, so the runtime never meets an invalid one (PXL-003, ADR-0047).",
		"Correct the pattern at the reported position; the PXL reference lists the supported syntax.", false,
	},
	{
		FormPhoneRegionUnknown, "FORM_PHONE_REGION_UNKNOWN", SeverityError, "Unknown phone region",
		"A phone validator names a region the phone table of pxl.phone.v1 does not know (STA-020, ADR-0047).",
		"Use an ISO 3166-1 alpha-2 region with a calling code, or omit the region to use the device locale's.", false,
	},
	{
		FormAsyncValidatorInvalid, "FORM_ASYNC_VALIDATOR_INVALID", SeverityError, "Invalid asynchronous validator",
		"An asynchronous validator's graph declares inputs, or an output other than `bool` or `string?`, or the validator belongs to a component shared across plugins, which has no graphs to run (STA-020, ADR-0047).",
		"Use a graph of the page or plugin that takes the field's value as its event and stops with true or null when the value is valid, false or a message otherwise.", false,
	},
	{
		FormFieldInitialMissing, "FORM_FIELD_INITIAL_MISSING", SeverityError, "Form field without an initial value",
		"A form field has no initial value and its type is not nullable, so the form could not start or be reset (STA-020).",
		"Give the field an initial value, such as \"\" for text, or make its type nullable.", false,
	},
	{
		FormNameConflict, "FORM_NAME_CONFLICT", SeverityError, "Form or field named twice",
		"A form has the name of another form or of a state entry of the same page or component, whose state it would replace, or two fields of a form share a name (STA-020).",
		"Rename the form or the field.", false,
	},
	{
		FormWriteInvalid, "FORM_WRITE_INVALID", SeverityError, "Form state written that cannot be",
		"A state action writes form state other than a field's value (`<form>.values.<field>`, with setState), its touched flag (`<form>.touched.<field>`, with setState) or the form's values whole (`<form>.values`, with setState, from runtime 0.6.0): errors, dirty flags and the status follow from the validators, and the whole form resets only through resetForm (STA-020).",
		"Write a field's value or touched flag, or the form's values, with setState, or use validateForm, submitForm or resetForm.", false,
	},
	{
		DataSourceConfigInvalid, "DATA_SOURCE_CONFIG_INVALID", SeverityError, "Invalid data source configuration",
		"The configuration of a REST or GraphQL data source, or of one of its operations, is not what the data layer runs: a property is unknown or missing, the method, path or GraphQL document is malformed, the base URL names no string variable, a cache policy or TTL is invalid, or an operation's input or output type is unknown; or a static source has no config.value, or a property besides it (DAT-001, DAT-003, DAT-010, ADR-0048).",
		"Correct the configuration as the data sources reference describes; the message names the property.", false,
	},
	{
		DataSourceDomainUndeclared, "DATA_SOURCE_DOMAIN_UNDECLARED", SeverityError, "Data source on an undeclared domain",
		"An environment's base URL of a data source is not an HTTPS URL on a domain the plugin declares in capabilities.networkDomains, so every request would be blocked at run time (DAT-030, SEC-080).",
		"Declare the domain in the plugin's capabilities, or correct the environment's base URL.", false,
	},
	{
		DataMappingInvalid, "DATA_MAPPING_INVALID", SeverityError, "Invalid response mapping",
		"A data source's selector, response type or transform cannot produce its declared type: the selector is malformed, a transform is given without a response type, or the transform's type is not the declared one (DAT-004).",
		"Declare the response type the selector yields and a transform that returns the source's type, or select the declared type directly.", false,
	},
	{
		DataPaginationInvalid, "DATA_PAGINATION_INVALID", SeverityError, "Invalid pagination",
		"A paginated data source does not declare a list type, names a style other than cursor, page or offset, lacks the parameter or selector its style needs, or asks for pages larger than the limit data.pageSize (DAT-011).",
		"Declare a list type and the parameters of the style, and keep pageSize within data.pageSize.", false,
	},
	{
		DataSourceSecretHeader, "DATA_SOURCE_SECRET_HEADER", SeverityError, "Credential in a data source header",
		"A data source or operation sets a header that carries credentials (Authorization, Cookie, an API key or token). Secrets never appear in bundles; the auth delegate supplies the user's token and calls needing server-held secrets go through a Plux Function (DAT-003, SEC-107).",
		"Remove the header and set auth to true to send the auth delegate's token, or call the API through a Plux Function.", false,
	},
	{
		DataStreamInvalid, "DATA_STREAM_INVALID", SeverityError, "Invalid stream configuration",
		"A WebSocket, SSE or GraphQL subscription source is not what the data layer runs: a property is unknown or missing, the path is malformed, a subscription document is not a subscription, or a source of another kind is configured as a stream (DAT-012, ADR-0048).",
		"Correct the configuration as the data sources reference describes; the message names the property.", false,
	},
	{
		DataOutboxInvalid, "DATA_OUTBOX_INVALID", SeverityError, "Invalid offline mutation",
		"An operation marked offlineCapable cannot be replayed: it reads (GET, or a GraphQL query) instead of mutating, or it is also a file transfer (DAT-020).",
		"Mark only mutating operations offlineCapable, and treat their output as optional.", false,
	},
	{
		DataTransferInvalid, "DATA_TRANSFER_INVALID", SeverityError, "Invalid file transfer",
		"An operation's upload or download is not what the data layer runs: it is not a REST operation, its method does not fit the direction, its body mode or file parameter is unknown, or it is combined with offlineCapable (DAT-031).",
		"Declare a REST operation with a transfer of kind upload (POST, PUT or PATCH) or download (GET), and a file parameter.", false,
	},

	// Schema and validation: local collections.
	{
		CollectionVersionInvalid, "COLLECTION_VERSION_INVALID", SeverityError, "Collection version not raised with its schema",
		"A local collection's fields, types or indexes differ from the previous release's, but its version was not raised, or its version is lower than the previous release's. Devices migrate by version, so a change under the same version would never reach them (DB-005).",
		"Raise the collection's `version` above the previous release's, and keep it from going down.", false,
	},
	{
		CollectionPlanRequired, "COLLECTION_PLAN_REQUIRED", SeverityError, "Destructive collection change without a migration plan",
		"A change loses stored data: a field is dropped, a field is added that is not nullable, a field's type narrows, or a collection disappears from the document without being listed in `droppedCollections`. It needs an explicit plan: a `migrations` entry that drops or resets the field, or the collection's ID in `droppedCollections` (DB-005).",
		"Declare the migration from the previous version with `drop` or `reset` naming the field, or make the new field nullable.", false,
	},
	{
		CollectionPlanInvalid, "COLLECTION_PLAN_INVALID", SeverityError, "Invalid collection migration plan",
		"A collection's migration plan can never run: it starts from a version that is not below the collection's version, two plans start from the same version, it drops a field the collection still declares, or it resets a field the collection does not declare; or a dropped collection is still declared (DB-005).",
		"Correct the plan as the message says.", false,
	},
	{
		CollectionKeyChanged, "COLLECTION_KEY_CHANGED", SeverityError, "Collection primary key changed",
		"The primary key of a local collection differs from the previous release's. Stored records are addressed by their key, so the change cannot be migrated (DB-005).",
		"Keep the primary key, or declare a new collection and copy the records with actions.", false,
	},
	{
		CollectionDestructive, "COLLECTION_DESTRUCTIVE", SeverityWarning, "Collection migration deletes data",
		"A declared migration drops or resets a field, or a collection is dropped: devices delete the stored values when they update. The publisher must acknowledge the warning (DB-005, SRV-051).",
		"Acknowledge the warning if the data is no longer needed, or keep the field.", false,
	},
	{
		DatabaseSourceInvalid, "DATABASE_SOURCE_INVALID", SeverityError, "Invalid database data source",
		"The configuration of a data source of kind database is not a query the runtime can watch: it names no collection the plugin or the app declares, a filter names a field or operator the collection cannot use or compares with a value of the wrong type, it sorts by a field that cannot be sorted, or its limit or offset is out of range (DB-006).",
		"Correct the configuration as the message says: collection, filter, orderBy, descending, limit and offset.", false,
	},
	{
		UnknownRoute, "UNKNOWN_ROUTE", SeverityError, "Unknown route",
		"A navigate action targets a route name that no page and no native route declares.",
		"Correct the route name, or add the page.", false,
	},
	{
		RouteParameterMissing, "ROUTE_PARAMETER_MISSING", SeverityError, "Route parameter missing at navigate",
		"A navigate action does not supply a required parameter of the target page or native route.",
		"Pass the parameter in the action's `params`.", false,
	},
	{
		RouteParameterTypeInvalid, "ROUTE_PARAMETER_TYPE_INVALID", SeverityError, "Route parameter has the wrong type",
		"A navigate action passes a parameter value whose type differs from the parameter's declared type, or a deep-link pattern reads a parameter whose type a link's text cannot carry (a list, a map or an object).",
		"Pass a value of the declared type; read only scalar and enum parameters from a link's path.", false,
	},
	{
		UnknownRouteParameter, "UNKNOWN_ROUTE_PARAMETER", SeverityError, "Unknown route parameter",
		"A navigate action passes a parameter that the target page or native route does not declare.",
		"Remove the parameter, or declare it on the target.", false,
	},
	{
		RedirectLoop, "REDIRECT_LOOP", SeverityError, "Redirect loop",
		"Pages redirect to each other unconditionally from `onEnter` in a cycle, so navigation would never settle.",
		"Break the cycle by guarding one of the redirects with a condition.", false,
	},
	{
		AnimationInvalid, "ANIMATION_INVALID", SeverityError, "Invalid animation timeline",
		"A timeline of a page is malformed: two timelines share a name, its keyframes are not in increasing time or run past the duration, a track has fewer keyframes than the limit anim.keyframesPerTrack allows or more, the duration exceeds anim.timelineDuration, or a driver names a node that does not exist (ANI-002, ANI-006).",
		"Name each timeline once, order keyframes by time within the duration, and keep them within the anim.* limits; the message names the timeline.", false,
	},
	{
		AnimationTargetInvalid, "ANIMATION_TARGET_INVALID", SeverityError, "Animation track targets nothing animatable",
		"A track names a node the page does not have, a prop the node's widget does not declare, or a prop whose type cannot be interpolated (only numbers, decimals and colours animate) (ANI-001, ANI-002).",
		"Target a node of the same page and a numeric or colour prop of its widget.", false,
	},
	{
		AnimationValueInvalid, "ANIMATION_VALUE_INVALID", SeverityError, "Keyframe value has the wrong type",
		"A keyframe's value is not a literal of the animated prop's type, or violates the prop's constraints (ANI-002).",
		"Write the keyframe as a literal of the prop's type.", false,
	},
	{
		TransitionInvalid, "TRANSITION_INVALID", SeverityError, "Invalid transition",
		"A custom route transition names no route timeline of the page, a route timeline animates a prop other than opacity, scale, slideX or slideY, or names a node, or a route timeline is used as anything but a transition (NAV-010).",
		"Declare a timeline with scope route in the page and name it in routeOptions.timeline.", false,
	},
	{
		AnimationExpensive, "ANIMATION_EXPENSIVE", SeverityWarning, "Animation that re-lays out the page every frame",
		"A timeline or an implicit animation changes a prop that affects layout (size, padding, margin, spacing, flex) of a node whose subtree is large, so every frame lays the subtree out again (ANI-008).",
		"Animate a transform (scale, slide) or opacity instead, which the compositor handles without layout.", false,
	},
	{
		AnimationOpacitySubtree, "ANIMATION_OPACITY_SUBTREE", SeverityWarning, "Opacity animated over a large subtree",
		"A timeline or an implicit animation changes the opacity of a node whose subtree has more nodes than the limit anim.compositedSubtree, which draws the subtree into an offscreen layer every frame (ANI-008).",
		"Fade the leaves instead, animate a smaller subtree, or use a transform.", false,
	},
	{
		AnimationTooManyTimelines, "ANIMATION_TOO_MANY_TIMELINES", SeverityWarning, "Many timelines can run together",
		"More timelines autoplay or run on a driver on one page than the limit anim.simultaneousTimelines, so they would all tick on every frame (ANI-008).",
		"Merge timelines, stagger their start, or start them from actions only when needed.", false,
	},
	{
		NodeAnimationInvalid, "NODE_ANIMATION_INVALID", SeverityError, "Invalid node animation",
		"A node's animation names a prop its widget does not declare or that cannot be interpolated, an empty hero tag, or an enter or exit transition on the page's root (ANI-001, ANI-003, ANI-004).",
		"Name animatable props of the widget, give the hero a non-empty tag, and put enter and exit transitions on inner nodes.", false,
	},

	// Schema and validation: capabilities and device actions.
	{
		CapabilityNotApproved, "CAPABILITY_NOT_APPROVED", SeverityError, "Capability not approved by the app",
		"A plugin declares a device API, network domain or function that the app document's capabilities do not approve. An app approves nothing it does not list (SEC-080, ADR-0051).",
		"Add the capability to the app document's capabilities if the app should allow it, or remove it from the plugin's capabilities.", false,
	},
	{
		DeviceCapabilityUndeclared, "DEVICE_CAPABILITY_UNDECLARED", SeverityError, "Device action without its capability",
		"A step runs a device action, such as pickImage or getLocation, or asks requestPermission for a permission, but the plugin does not declare the device API it needs in capabilities.deviceApis, so the runtime would block it (SEC-080).",
		"Declare the device API named in the message in the plugin's capabilities, or remove the step.", false,
	},
	{
		OpenURLDomainUndeclared, "OPEN_URL_DOMAIN_UNDECLARED", SeverityError, "openUrl on an undeclared domain",
		"An openUrl step opens an HTTPS URL on a domain the plugin does not declare in capabilities.networkDomains, or a URL that is not HTTPS and not one of the app's deep links, so the runtime would block it (SEC-080).",
		"Declare the domain in the plugin's capabilities, or open a deep link of the app instead.", false,
	},
	{
		HostBuildLacksPackage, "HOST_BUILD_LACKS_PACKAGE", SeverityWarning, "Host build lacks a Plux package",
		"The release uses a device action whose optional package, such as plux_media, plux_scanner or plux_location, is not among the packages that the native catalogue of one of the app's host builds records. On devices of that build the step fails with a permission error (RT-060, REL-080).",
		"Ship a host build that installs and registers the package and upload its catalogue with plux native sync, or keep the release from using the action; the publisher acknowledges the warning to publish anyway.", false,
	},

	// Schema and validation: form scopes.
	{
		FormScopeInvalid, "FORM_SCOPE_INVALID", SeverityError, "FormScope names no form",
		"A FormScope's form is not a literal naming a form that the page or component declares, so the form root below it would have no state to read (STA-020).",
		"Set form to the literal name of a form declared in the page's or component's forms.", false,
	},

	{
		CollectionKeyTypeInvalid, "COLLECTION_KEY_TYPE_INVALID", SeverityError, "Collection primary key field of an unsupported type",
		"A primary key field of a local collection is not a string or an int, or is nullable, so records cannot be addressed by it (DB-004).",
		"Use string or int, not nullable, for primary key fields.", false,
	},

	// Import: OpenAPI and GraphQL data sources.
	{
		ImportDocumentInvalid, "IMPORT_DOCUMENT_INVALID", SeverityError, "Document cannot be imported",
		"The OpenAPI document or GraphQL schema or operations file could not be read, parsed or validated, so nothing can be imported from it (DAT-002).",
		"Fix the reported problem in the source document and import again.", false,
	},
	{
		ImportConstructUnsupported, "IMPORT_CONSTRUCT_UNSUPPORTED", SeverityWarning, "Construct has no Plux type",
		"An operation uses a construct that no Plux type expresses, such as a polymorphic schema, a non-JSON body or a recursive type. The operation is left out of the import rather than typed loosely (DAT-002, SCH-010).",
		"Simplify the operation in the source document, or write the data source by hand.", false,
	},
	{
		ImportOperationInvalid, "IMPORT_OPERATION_INVALID", SeverityError, "Operation is invalid against its schema",
		"A GraphQL operation does not validate against the schema, or is not a single named query or mutation, so it cannot be imported as a typed operation (DAT-002).",
		"Correct the operation so it validates against the schema, and give it a name.", false,
	},
	{
		ImportOutputInvalid, "IMPORT_OUTPUT_INVALID", SeverityError, "Imported data sources fail validation",
		"The data sources produced by the import do not validate against the document schema, so they are not written (DAT-002, SCH-040).",
		"Report the source document that produced the failure; the importer must not emit a document the schema rejects.", false,
	},
	// Plux Test: scenarios and runs.
	{
		ScenarioFileInvalid, "SCENARIO_FILE_INVALID", SeverityError, "Scenario file does not match its schema",
		"A scenario file has a value the scenario schema does not allow: a missing or unknown key, a value of the wrong type, or a step or expectation with more than one key (TST-001).",
		"Fix the value at the reported line and column; scenario.schema.json lists the allowed keys of a scenario, its given, its steps and its expectations.", false,
	},
	{
		ScenarioSyntaxInvalid, "SCENARIO_SYNTAX_INVALID", SeverityError, "Scenario file is not valid YAML or JSON",
		"A scenario file cannot be parsed, so none of its scenarios can run (TST-001).",
		"Fix the syntax at the reported line and column.", false,
	},
	{
		ScenarioReferenceUnknown, "SCENARIO_REFERENCE_UNKNOWN", SeverityError, "Scenario names something the project does not have",
		"A scenario's page route, exposed state entry or data source is not declared by the project, so the scenario could never run against it (TST-001).",
		"Use the name the project declares, or declare the page, the exposed state entry or the data source.", false,
	},
	{
		ScenarioUnsupported, "SCENARIO_UNSUPPORTED", SeverityError, "Scenario uses something plux test cannot run yet",
		"The scenario tests a flow, which the runtime offers no public way to start on its own, or replaces a data source's mock value, which needs a release of its own; only pages and the declared mocks run (TST-001, ADR-0052).",
		"Start the scenario at the page that calls the flow and expect the flow's actions to have been called; select a data source's declared mock by its state only.", false,
	},
	{
		ScenarioNameDuplicate, "SCENARIO_NAME_DUPLICATE", SeverityError, "Two scenarios of a file share a name",
		"Reports and the generated tests name each scenario by file and name, so a repeated name cannot be told apart (TST-002).",
		"Rename one of the scenarios.", false,
	},
	{
		TestHarnessFailed, "TEST_HARNESS_FAILED", SeverityError, "The Flutter test harness could not run",
		"plux test could not build or start the generated Flutter test project: the Flutter SDK is missing, its dependencies could not be resolved, or the process failed before reporting results (TST-002).",
		"Install Flutter, or pass its path with --flutter, and check the output above for the failing step.", false,
	},
	{
		ScenarioFilesNone, "SCENARIO_FILES_NONE", SeverityWarning, "No scenario files found",
		"The project's tests pattern matches no scenario file, so plux test has nothing to run (TST-002).",
		"Add a file such as tests/home.scenario.yaml, or set tests in plux.yaml to where the scenarios are.", false,
	},

	// Schema and validation: limits and budgets.
	{
		PageNodeBudget, "PAGE_NODE_BUDGET", SeverityWarning, "Page exceeds its node budget",
		"The page has more nodes than its budget. Above the warning threshold it is reported; above the hard budget publication fails (CMP-040, spec §30.3).",
		"Split the page, move repeated content into a list with an item template, or reuse a component.", false,
	},
	{
		PageDepthBudget, "PAGE_DEPTH_BUDGET", SeverityWarning, "Page tree too deep",
		"The page's node tree is deeper than its budget (CMP-040).",
		"Flatten redundant wrappers, or extract subtrees into components.", false,
	},
	{
		PageBuildCostBudget, "PAGE_BUILD_COST_BUDGET", SeverityWarning, "Page build cost too high",
		"The page's estimated build cost, the sum of its widgets' cost hints, exceeds its budget (CMP-040).",
		"Replace eagerly built content with lazily built lists, or split the page.", false,
	},
	{
		PageImageBudget, "PAGE_IMAGE_BUDGET", SeverityWarning, "Page images too large",
		"The images bundled for the page exceed their byte budget (CMP-040).",
		"Use smaller images or load them from the network.", false,
	},
	{
		PageAnimationBudget, "PAGE_ANIMATION_BUDGET", SeverityWarning, "Too many animations",
		"The page can run more concurrent animations than its budget (CMP-040).",
		"Reduce the number of simultaneous animations.", false,
	},
	{
		LimitExceeded, "LIMIT_EXCEEDED", SeverityError, "Limit exceeded",
		"A document or release exceeds a limit from the limits registry, such as pages per plugin, string prop size or bundle size (spec §30.4).",
		"Reduce the size, or ask an administrator to raise the limit at a higher level.", false,
	},
	{
		LimitApproaching, "LIMIT_APPROACHING", SeverityWarning, "Limit nearly reached",
		"A value has reached its warning threshold, by default 80% of its limit (LIM-003).",
		"Plan to reduce the size before the limit is reached.", false,
	},

	// Schema and validation: accessibility, security and store policy.
	{
		AccessibleNameMissing, "ACCESSIBLE_NAME_MISSING", SeverityWarning, "Interactive node without accessible name",
		"An interactive node has no semantics label and no visible text from which one can be derived, so screen readers cannot announce it (WGT-013, A11Y-002).",
		"Set `semantics.label`, or give the node visible text.", false,
	},
	{
		ImageAlternativeMissing, "IMAGE_ALTERNATIVE_MISSING", SeverityWarning, "Image without alternative text",
		"An image has no `semanticLabel`, no `semantics.label` and is not marked decorative, so screen readers cannot describe it (A11Y-002).",
		"Set `semanticLabel` or `semantics.label`, or mark the image `semantics.decorative`.", false,
	},
	{
		ContrastInsufficient, "CONTRAST_INSUFFICIENT", SeverityWarning, "Contrast below WCAG 2.2 AA",
		"The contrast ratio of a text or component colour against its background is below 4.5:1 (3:1 for large text and UI components) in a theme variant (A11Y-003).",
		"Choose colours with a higher contrast ratio in every theme variant.", false,
	},
	{
		TouchTargetTooSmall, "TOUCH_TARGET_TOO_SMALL", SeverityWarning, "Touch target too small",
		"An interactive node has a fixed size below 44 x 44 logical pixels, or below 48 x 48 when the app targets Android (A11Y-004).",
		"Enlarge the node, or remove the fixed size so the platform padding applies.", false,
	},
	{
		FixedHeightText, "FIXED_HEIGHT_TEXT", SeverityWarning, "Text under a fixed height",
		"A text node sits under an ancestor with a fixed height, which clips the text when the user scales it (A11Y-005).",
		"Remove the fixed height or use a minimum height.", false,
	},
	{
		FocusOrderInvalid, "FOCUS_ORDER_INVALID", SeverityWarning, "Focus order invalid",
		"Sibling nodes in one group or page declare duplicate or non-dense `focusOrder` values (A11Y-006).",
		"Number the focus order of siblings 1, 2, 3 without gaps or repeats.", false,
	},
	{
		HeadingLevelInvalid, "HEADING_LEVEL_INVALID", SeverityWarning, "Heading level skipped",
		"A heading level skips more than one level from the previous heading of the page (A11Y-006).",
		"Use consecutive heading levels.", false,
	},
	{
		LiveRegionStatic, "LIVE_REGION_STATIC", SeverityWarning, "Live region with constant content",
		"A node is a live region but its label or text never changes, so it announces nothing useful (A11Y-006).",
		"Bind the content to state, or remove `liveRegion`.", false,
	},
	{
		ContrastNotChecked, "CONTRAST_NOT_CHECKED", SeverityInfo, "Contrast not checked",
		"A colour or background depends on an expression, a translucent colour or gradient, an image or a theme the compiler cannot see, so its contrast was not checked (A11Y-003). A gradient of known colours is checked against every colour it blends through.",
		"Check the contrast at run time, or use literal colours or theme tokens.", false,
	},
	{
		A11yWaiverInvalid, "A11Y_WAIVER_INVALID", SeverityError, "Accessibility waiver invalid",
		"An accessibility waiver names an unknown check or has a justification shorter than ten characters (A11Y-008).",
		"Name a known check and justify the waiver in at least ten characters.", false,
	},
	{
		A11yWaiverPermissionRequired, "A11Y_WAIVER_PERMISSION_REQUIRED", SeverityError, "Accessibility waiver needs permission",
		"Under the maximum profile an accessibility waiver needs the `a11y.waive` permission of the saving principal (A11Y-008).",
		"Ask a principal with `a11y.waive` to save the waiver.", false,
	},
	{
		SecretLikeValue, "SECRET_LIKE_VALUE", SeverityError, "Secret-like value detected",
		"A literal looks like an API key, token, private key or password. Bundles are readable on devices, so secrets must never be shipped in them (DAT-003).",
		"Keep the secret on the server and use it through a Plux Function or the host's auth delegate.", false,
	},
	{
		SensitiveValueExposed, "SENSITIVE_VALUE_EXPOSED", SeverityError, "Sensitive value exposed",
		"A value tagged `sensitive` flows into analytics, logs or another sink where sensitive data is forbidden (SCH-012).",
		"Remove the value from the sink, or pass a non-sensitive derivative such as a masked form.", false,
	},
	{
		InsecureURL, "INSECURE_URL", SeverityError, "Insecure URL",
		"A literal URL uses `http:`. All network access from Plux uses TLS.",
		"Use an `https:` URL.", false,
	},
	{
		ExecutableContent, "EXECUTABLE_CONTENT", SeverityError, "Executable content not allowed",
		"A document or asset carries code in a form that would run outside the PXL VM and the action interpreter (SEC-054).",
		"Express the logic with actions and PXL, or as a Plux Function.", false,
	},
	{
		DirectSourceAssuranceUnenforceable, "DIRECT_SOURCE_ASSURANCE_UNENFORCEABLE", SeverityWarning, "Direct data source assurance cannot be enforced",
		"A data source with route `direct` declares requiresAssurance, which the server cannot enforce on a call that does not pass through it (SEC-030).",
		"Route the data source through the gateway, or remove requiresAssurance.", false,
	},

	// Localisation and translation import.
	{
		LocaleUnsupported, "LOCALE_UNSUPPORTED", SeverityError, "Locale not supported",
		"The locale is not in the CLDR data pinned by this release, so its plural rules, dates and numbers cannot be formatted (I18N-002).",
		"Choose a locale from the supported list, or remove it from the release's locales.", false,
	},
	{
		MessageSyntaxInvalid, "MESSAGE_SYNTAX_INVALID", SeverityError, "Message syntax invalid",
		"A translatable message is not valid ICU MessageFormat, so it cannot be parsed (I18N-001).",
		"Fix the braces, plural and select blocks of the message; the error's details give the position.", false,
	},
	{
		MessageArgumentUndeclared, "MESSAGE_ARGUMENT_UNDECLARED", SeverityError, "Message argument undeclared",
		"A message uses an argument that the key does not declare, so the runtime has no value to put in its place (I18N-001).",
		"Declare the argument on the key, or remove it from the message.", false,
	},
	{
		MessageArgumentTypeMismatch, "MESSAGE_ARGUMENT_TYPE_MISMATCH", SeverityError, "Message argument type mismatch",
		"A message uses an argument as a number, date or plural while the key declares it with another type (I18N-001).",
		"Make the argument's declared type match its use in the message.", false,
	},
	{
		PluralCategoryInvalid, "PLURAL_CATEGORY_INVALID", SeverityError, "Plural category not in locale",
		"A plural branch names a category that the message's locale does not have, so no count can select it (I18N-001).",
		"Remove the branch, or use the categories the locale defines; `other` is always required.", false,
	},
	{
		PluralOtherMissing, "PLURAL_OTHER_MISSING", SeverityError, "Plural other branch missing",
		"A plural message has no `other` branch, so a count that matches no other category has no text to show (I18N-001).",
		"Add an `other` branch to the plural.", false,
	},
	{
		TranslationMissing, "TRANSLATION_MISSING", SeverityWarning, "Translation missing",
		"A locale of the release has no translation for a key, so the runtime falls back to the source locale for that key (I18N-006).",
		"Translate the key for the locale, or accept the fallback.", false,
	},
	{
		TranslationTooLong, "TRANSLATION_TOO_LONG", SeverityError, "Translation too long",
		"A translation is longer than the key's maxLength, so it would overflow the layout it is shown in (I18N-007).",
		"Shorten the translation, or raise the key's maxLength if the layout allows it.", false,
	},
	{
		TranslationKeyUnused, "TRANSLATION_KEY_UNUSED", SeverityWarning, "Translation key unused",
		"A translation key is not referenced by any document of the plugin, so it is shipped without being shown (I18N-007).",
		"Remove the key, or use it in a document.", false,
	},
	{
		LiteralTextUntranslated, "LITERAL_TEXT_UNTRANSLATED", SeverityWarning, "Literal text not translated",
		"A translatable property holds literal text instead of a translation key, so it is shown in one language in every locale (I18N-007).",
		"Replace the literal with a translation key.", false,
	},
	{
		TranslationNotApproved, "TRANSLATION_NOT_APPROVED", SeverityInfo, "Translation not approved",
		"A translation was left out of the release because requireApprovedTranslations is set and the translation is not approved (I18N-008).",
		"Approve the translation, or accept that the locale falls back to the source.", false,
	},
	{
		CalendarUnsupported, "CALENDAR_UNSUPPORTED", SeverityError, "Calendar unsupported",
		"The calendar named for a locale is not one the runtime implements (I18N-003).",
		"Choose a calendar from the supported list, or use the locale's default calendar.", false,
	},
	{
		NumberingSystemUnsupported, "NUMBERING_SYSTEM_UNSUPPORTED", SeverityError, "Numbering system unsupported",
		"The numbering system named for a locale is not one the pinned CLDR data defines (I18N-003).",
		"Choose a numbering system from the supported list, or use the locale's default.", false,
	},
	{
		LocaleOverrideInvalid, "LOCALE_OVERRIDE_INVALID", SeverityError, "Locale override invalid",
		"A locale override names a locale that is malformed or not one of the release's locales, so it cannot be applied (I18N-012).",
		"Use a BCP 47 tag from the release's locales, or remove the override.", false,
	},
	{
		PseudoLocaleInProduction, "PSEUDO_LOCALE_IN_PRODUCTION", SeverityError, "Pseudo-locale in production",
		"A pseudo-locale, used to test layout and encoding, is included in a production release (I18N-010).",
		"Remove the pseudo-locale from the production release; keep it in test builds only.", false,
	},
	{
		CalendarOutOfTable, "CALENDAR_OUT_OF_TABLE", SeverityWarning, "Calendar outside its table",
		"The Umm al-Qura calendar is used outside the years 1300 to 1600 AH covered by its table, so tabular arithmetic is used for those dates (I18N-003).",
		"Accept the tabular approximation, or use a date within the table's range.", false,
	},
	{
		ConfirmationInvalid, "CONFIRMATION_INVALID", SeverityError, "Confirmation cannot be shown",
		"What a person is asked to confirm needs a title, a label for every row and a word for every code in each language of the app, without placeholders, and a way to check the signature. One of them is missing (SEC-028).",
		"Add the named translation in the named language, or correct the data source's confirmation.", false,
	},
	{
		TranslationImportInvalid, "TRANSLATION_IMPORT_INVALID", SeverityError, "Translation import invalid",
		"The imported translation file is not valid for its format, so no translation from it was applied (I18N-009).",
		"Export the file again from the translation tool in a supported format, and check its structure.", false,
	},
	{
		TranslationImportKeyUnknown, "TRANSLATION_IMPORT_KEY_UNKNOWN", SeverityError, "Imported key unknown",
		"The imported file has a translation for a key that the plugin does not declare, so it cannot be applied (I18N-009).",
		"Remove the key from the file, or declare it in the plugin.", false,
	},
	{
		TranslationImportSourceChanged, "TRANSLATION_IMPORT_SOURCE_CHANGED", SeverityWarning, "Source text changed since translation",
		"The source text of a key changed after it was translated, so the imported translation is out of date and its key is reset to translated (I18N-009).",
		"Review the translation against the new source text and approve it again.", false,
	},
	{
		TranslationImportDowngraded, "TRANSLATION_IMPORT_DOWNGRADED", SeverityWarning, "Imported status lowered to translated",
		"The file asks for approved or final status, which only a translation approver may set, so the entries are stored as translated (I18N-008, I18N-009).",
		"Have a translation approver approve the entries in Studio or import the file.", false,
	},

	// Compiler and PXL.
	{
		PolicyDocumentInvalid, "POLICY_DOCUMENT_INVALID", SeverityError, "Policy document invalid",
		"A policy document does not match its schema or names an unknown rule.",
		"Correct the policy document against its schema and save it again.", false,
	},
	{
		UnknownFlagType, "UNKNOWN_FLAG_TYPE", SeverityError, "Unknown flag type",
		"A flag declares a type that is not one of the registered flag types.",
		"Use a registered flag type.", false,
	},
	{
		VariantWithoutControl, "VARIANT_WITHOUT_CONTROL", SeverityError, "Variant without a control",
		"An experiment or variant set has variants but none is marked as the control.",
		"Mark exactly one variant as the control.", false,
	},
	{
		VariantWeightsInvalid, "VARIANT_WEIGHTS_INVALID", SeverityError, "Variant weights do not sum to 100",
		"The weights of the variants of an experiment do not add up to 100.",
		"Adjust the weights so that they sum to 100.", false,
	},
	{
		SegmentRuleInvalid, "SEGMENT_RULE_INVALID", SeverityError, "Segment rule invalid",
		"A segment rule is malformed or uses an attribute or operator the segment grammar does not define.",
		"Correct the rule so that it uses only defined attributes and operators.", false,
	},
	{
		PXLSyntaxError, "PXL_SYNTAX_ERROR", SeverityError, "PXL syntax error",
		"The expression does not follow the PXL grammar at the reported position.",
		"Correct the expression; the PXL reference describes the grammar.", false,
	},
	{
		PXLTypeMismatch, "PXL_TYPE_MISMATCH", SeverityError, "PXL type mismatch",
		"An operator, function or use site receives a value of a type it does not accept.",
		"Convert the value explicitly, e.g. `double(x)` or `decimal(x)`, or use a matching operator.", false,
	},
	{
		PXLUnknownIdentifier, "PXL_UNKNOWN_IDENTIFIER", SeverityError, "Unknown identifier",
		"The expression uses a root or variable that is not available at this use site (spec Appendix E.2).",
		"Use a root available here, such as `page`, `params` or `item`, or declare the state entry.", false,
	},
	{
		PXLUnknownFunction, "PXL_UNKNOWN_FUNCTION", SeverityError, "Unknown function",
		"The expression calls a function that is not in the PXL standard library.",
		"Correct the function name; the PXL reference lists every function.", false,
	},
	{
		PXLWrongArgumentCount, "PXL_WRONG_ARGUMENT_COUNT", SeverityError, "Wrong number of arguments",
		"A function or macro is called with more or fewer arguments than it takes.",
		"Pass the arguments given by the function's signature.", false,
	},
	{
		PXLNullableAccess, "PXL_NULLABLE_ACCESS", SeverityError, "Access on a nullable value",
		"The expression reads a field of, or calls a function on, a value that may be null.",
		"Use null-safe navigation (`a?.b`) or provide a default (`a ?? b`).", false,
	},
	{
		PXLDecimalDivision, "PXL_DECIMAL_DIVISION", SeverityError, "Decimal division needs a scale and rounding mode",
		"Decimal division can produce infinitely many digits, so PXL requires the scale and rounding mode to be stated (PXL-005).",
		"Write `div(a, b, scale, mode)`, e.g. `div(total, 3d, 2, \"halfEven\")`.", false,
	},
	{
		PXLCurrencyMismatch, "PXL_CURRENCY_MISMATCH", SeverityError, "Currency mismatch",
		"Money values in different currencies are added, subtracted or compared.",
		"Convert one amount into the other currency before combining them.", false,
	},
	{
		PXLInvalidLiteral, "PXL_INVALID_LITERAL", SeverityError, "Invalid literal",
		"A literal is malformed or out of range, such as an integer beyond 64 bits or an invalid string escape.",
		"Correct the literal.", false,
	},
	{
		PXLBudgetExceeded, "PXL_BUDGET_EXCEEDED", SeverityError, "Operation budget exceeded at compile time",
		"Evaluating a constant expression at compile time needed more operations than the budget allows (PXL-001).",
		"Simplify the expression.", false,
	},
	{
		PXLConstantError, "PXL_CONSTANT_ERROR", SeverityError, "Constant expression always fails",
		"The expression is constant, and evaluating it at compile time fails, for example by dividing by zero or overflowing.",
		"Correct the expression so it evaluates without error.", false,
	},
	{
		PXLUnknownField, "PXL_UNKNOWN_FIELD", SeverityError, "Unknown field",
		"The expression reads a field that the value's type does not declare.",
		"Correct the field name, or declare the field in the type.", false,
	},
	{
		PXLFeatureRequired, "PXL_FEATURE_REQUIRED", SeverityInfo, "Function needs a runtime feature",
		"The expression calls a standard-library function that runtimes evaluate from a later feature, such as locale-aware formatting. The bundle declares the feature, and runtimes without it keep their last compatible release (ADR-0009).",
		"No action is needed if the app's installed runtimes support the feature.", false,
	},
	{
		PXLUnknownEnumMember, "PXL_UNKNOWN_ENUM_MEMBER", SeverityError, "Unknown enum member",
		"A string compared with an enum value is not one of the enum's members.",
		"Use one of the members listed in the message.", false,
	},
	{
		PXLInvalidMacro, "PXL_INVALID_MACRO", SeverityError, "Invalid macro call",
		"A macro such as `map` or `filter` needs a variable name and an expression over it, called on a list, e.g. `items.map(x, x.price)`.",
		"Call the macro on a list with a variable name and an expression.", false,
	},
	{
		PXLExpressionTooComplex, "PXL_EXPRESSION_TOO_COMPLEX", SeverityError, "Expression too complex",
		"The expression exceeds the length or nesting depth the compiler accepts.",
		"Split the logic into computed state entries or a Plux Function.", false,
	},
	{
		PXLRegexInvalid, "PXL_REGEX_INVALID", SeverityError, "Invalid regular expression",
		"A pattern of `matches` is not in the pxl.regex.v1 subset of RE2: for example an unbalanced group, a lookaround, a backreference, a lazy quantifier or an unknown escape (schema/pxl/regex.md).",
		"Correct the pattern at the reported position; the PXL reference lists the supported syntax.", false,
	},
	{
		PXLRegexNotConstant, "PXL_REGEX_NOT_CONSTANT", SeverityError, "Regular expression is not a constant",
		"The pattern of `matches` is computed, so it cannot be compiled and checked at publish time.",
		"Write the pattern as a string literal.", false,
	},
	{
		PXLRegexTooLarge, "PXL_REGEX_TOO_LARGE", SeverityError, "Regular expression too large",
		"A pattern of `matches` exceeds the limits pxl.regexPatternLength, pxl.regexProgramSize or pxl.regexRepeat, which keep matching bounded on devices.",
		"Shorten the pattern or reduce its repetition counts; an installation may raise the limits within their maximums.", false,
	},
	{
		PXLUnknownPhoneRegion, "PXL_UNKNOWN_PHONE_REGION", SeverityError, "Unknown phone region",
		"The region of `isPhone` is a literal that is not a two-letter region with phone metadata (schema/pxl/phone.md).",
		"Use an ISO 3166 region code such as \"GB\", or pass the region from state or `device`.", false,
	},
	{
		InternalCompilerError, "INTERNAL_COMPILER_ERROR", SeverityError, "Internal compiler error",
		"The compiler met an unexpected condition. This is a bug: the compiler must report problems as diagnostics and never crash (CMP-052).",
		"Report the input to the Plux maintainers.", false,
	},
	{
		ContentIDCollision, "CONTENT_ID_COLLISION", SeverityError, "Content identifier collision",
		"Two different PXL programs or style objects received the same 64-bit content identifier (ADR-0002). This is extremely unlikely.",
		"Report the input to the Plux maintainers; changing either value avoids the collision.", false,
	},

	// Release and sync.
	{
		ExperimentKeyUnknown, "EXPERIMENT_KEY_UNKNOWN", SeverityError, "Experiment key unknown",
		"A variant or winner refers to an experiment key that the app does not define.",
		"Use the key of an experiment defined in the app.", false,
	},
	{
		WinnerNotAVariant, "WINNER_NOT_A_VARIANT", SeverityError, "Winner is not a variant of the experiment",
		"The variant chosen for promotion is not one of the variants of the experiment.",
		"Choose one of the variants the experiment defines.", false,
	},
	{
		VariantTreeExceedsBudget, "VARIANT_TREE_EXCEEDS_BUDGET", SeverityError, "Variant tree exceeds the node budget",
		"Applying the variant gives a page more nodes than the node budget allows.",
		"Reduce the variant, or split the page.", false,
	},
	{
		ChannelBlockedElement, "CHANNEL_BLOCKED_ELEMENT", SeverityError, "Element not available on an enabled channel",
		"A widget or action that a text channel cannot run is reachable on a channel the plugin enables (CHN-005).",
		"Hide the element on the channel, give it an alternative for the channel, or exclude the page from the channel.", false,
	},
	{
		ChannelAlternativeInvalid, "CHANNEL_ALTERNATIVE_INVALID", SeverityError, "Channel alternative invalid",
		"The alternative of an element for a text channel does not type-check like the element it replaces, or is itself not available on the channel (CHN-006).",
		"Give the alternative the outputs and branches the original has, and build it from elements the channel can run.", false,
	},
	{
		ChannelLabelTooLong, "CHANNEL_LABEL_TOO_LONG", SeverityError, "Channel label too long",
		"A label or text form for a text channel does not fit the smallest screen of the channel in one of the app's languages (USSD-016).",
		"Shorten the label, or let the text wrap over several screens.", false,
	},
	{
		ChannelStoreModeMissing, "CHANNEL_STORE_MODE_MISSING", SeverityError, "No user-data store chosen",
		"The plugin uses device storage and is enabled on a text channel, and its app has not chosen where user data of text channels is kept (CHN-015).",
		"Choose the Plux-hosted or the institution-hosted user-data store in the app's channel settings.", false,
	},
	{
		ChannelPageInvalid, "CHANNEL_PAGE_INVALID", SeverityError, "Channel page or menu entry invalid",
		"A home-menu entry names a page that does not exist or is excluded from the channel, or a page of a text channel only is the target of a route the Flutter channel can take (CHN-007).",
		"Point the entry at an included page, and link pages of a text channel only from other pages of that channel.", false,
	},
	{
		SMSTemplateInvalid, "SMS_TEMPLATE_INVALID", SeverityError, "SMS template invalid",
		"sendSms names a template the plugin does not declare, or the template's parameters, languages or length do not fit (CHN-027).",
		"Declare the template with every parameter and language, within the limits sms.templateChars and sms.segmentsPerMessage.", false,
	},
	{
		ChannelNotPublishable, "CHANNEL_NOT_PUBLISHABLE", SeverityError, "Channel settings incomplete",
		"A text channel is enabled, and its settings lack something the channel needs, such as an auth delegate for a page that requires a signed-in user (USSD-020).",
		"Complete the app's channel settings, or disable the channel for the plugin.", false,
	},
	{
		ManifestSignatureInvalid, "MANIFEST_SIGNATURE_INVALID", SeverityError, "Manifest signature invalid",
		"The manifest is not signed by a key the app trusts, is not in canonical form, or names another app, environment or channel (SEC-052, ADR-0029).",
		"The device keeps its current release. Check that the app embeds the environment's keys from `plux pull`, and that the server signs with that environment's key.", false,
	},
	{
		ManifestExpired, "MANIFEST_EXPIRED", SeverityError, "Manifest expired",
		"The manifest's expiry has passed by the device's clock: the server has stopped re-signing it, a network path is replaying an old one, or the device clock is ahead (SEC-052).",
		"The device keeps its current release. Check that the worker role is running and re-signing manifests; check the device clock.", false,
	},
	{
		RollbackRejected, "ROLLBACK_REJECTED", SeverityError, "Rollback attempt rejected",
		"The manifest's release sequence is lower than one this device has already accepted for the channel (SEC-055). Rollbacks are published as new, higher sequences (REL-006).",
		"The device keeps its current release. Roll back by promoting the earlier content as a new release.", false,
	},
	{
		UnsupportedRequiredFeature, "UNSUPPORTED_REQUIRED_FEATURE", SeverityError, "Unsupported required feature",
		"The bundle requires a feature that this runtime does not support (BND-008).",
		"Devices keep their last compatible release. Update the app to a runtime with the feature, or avoid the feature in the release.", false,
	},
	{
		PatchHashMismatch, "PATCH_HASH_MISMATCH", SeverityError, "Hash mismatch after patch",
		"A section or bundle rebuilt from a delta does not have the hash the delta and the manifest name: the delta was made against another base, or it is corrupt (ADR-0003, SYN-011).",
		"Download the full bundle instead of the delta.", false,
	},
	{
		DeltaMalformed, "DELTA_MALFORMED", SeverityError, "Malformed delta",
		"The delta's header or instructions are invalid: wrong magic or version, a truncated instruction, an unknown operation or a size beyond the limits (ADR-0003).",
		"Download the full bundle instead of the delta.", false,
	},
	{
		RevertedToLastKnownGood, "REVERTED_TO_LAST_KNOWN_GOOD", SeverityError, "Reverted to last known good release",
		"A newly activated release caused three or more fatal errors or crashes within its first two launches, so the device went back to the previous release and pinned it until a newer sequence arrives (SYN-006).",
		"Inspect the release's error reports, fix the cause and publish a new release; devices move on automatically.", false,
	},
	{
		DiskQuotaExceeded, "DISK_QUOTA_EXCEEDED", SeverityError, "Disk quota exceeded",
		"Staging the release would exceed the device's disk quota for Plux (`device.diskQuota`), or the device ran out of storage while writing it. The active release is untouched (SYN-012).",
		"Reduce the release's size, raise the quota in the app's limits, or free storage on the device.", false,
	},
	{
		BundleMalformed, "BUNDLE_MALFORMED", SeverityError, "Malformed bundle",
		"The container header or section directory is invalid: wrong magic or version, unknown flags, overlapping or misaligned sections, a size mismatch or a header hash mismatch (BND-003).",
		"Rebuild the bundle. A malformed bundle is never loaded.", false,
	},
	{
		SectionHashMismatch, "SECTION_HASH_MISMATCH", SeverityError, "Section hash mismatch",
		"A section's SHA-256 differs from the hash in the directory: the bundle is corrupt or has been tampered with (BND-005).",
		"Download or rebuild the bundle.", false,
	},
	{
		SectionVerificationFailed, "SECTION_VERIFICATION_FAILED", SeverityError, "Section failed verification",
		"A section is not a well-formed FlatBuffers buffer of its kind, or exceeds the verifier's limits (BND-006).",
		"Rebuild the bundle; a section that fails verification is never read.", false,
	},
	{
		BundleEncryptedUnsupported, "BUNDLE_ENCRYPTED_UNSUPPORTED", SeverityError, "Encrypted bundle not supported",
		"The bundle is marked as encrypted, which this reader does not support (SEC-053).",
		"Use a reader that supports confidential bundles.", false,
	},
	{
		TransportDecodingFailed, "TRANSPORT_DECODING_FAILED", SeverityError, "Transport decoding failed",
		"The zstd transport encoding is corrupt, or it decompresses to more than the declared size or the configured limit (BND-007).",
		"Download the bundle again.", false,
	},
	{
		AssetHashMismatch, "ASSET_HASH_MISMATCH", SeverityError, "Asset file hash mismatch",
		"An asset file's SHA-256 differs from the hash its signed bundle lists: the download is corrupt or has been tampered with (AST-001).",
		"Nothing to change in the app: the runtime discards the file and keeps the active release; sync again, and check the CDN or proxy if it persists.", false,
	},
	{
		SyncFailed, "SYNC_FAILED", SeverityError, "Sync failed",
		"The runtime could not complete a sync: the server was unreachable or answered with an error, a download failed after its retries, or a bundle failed verification after the full-bundle retry (SYN-010, SYN-011). The cause is in the error's details.",
		"The device keeps its current release and retries at the next start or manual sync. Check the server's health and the device's connectivity.", false,
	},
	{
		AccessibilityBlocksPublish, "ACCESSIBILITY_BLOCKS_PUBLISH", SeverityError, "Accessibility check blocks publish",
		"The release's accessibility policy refused the publish because a blocking accessibility finding is present (A11Y-002).",
		"Fix the findings listed in the error's details, or lower the policy in a reviewed configuration.", false,
	},
	{
		GoldenRunMissing, "GOLDEN_RUN_MISSING", SeverityError, "Golden test run missing",
		"The release's policy requires golden image tests, and no run for this plugin version is recorded (TST-003).",
		"Run the golden tests for the plugin version and upload the results before publishing.", false,
	},
	{
		GoldenDifferenceUnapproved, "GOLDEN_DIFFERENCE_UNAPPROVED", SeverityError, "Golden difference not approved",
		"A golden image differs from its baseline and the difference has not been approved, so the publish is refused (TST-003).",
		"Review the difference and approve it, or fix the rendering that changed.", false,
	},
	{
		ReleaseProfileBelowEnvironment, "RELEASE_PROFILE_BELOW_ENVIRONMENT", SeverityError, "Release profile below the environment's",
		"The release was compiled for a security profile that is less strict than the environment's effective profile, so it cannot be published or promoted into it (SEC-180).",
		"Publish a release compiled with the environment's profile or a stricter one, or lower the environment's profile in a reviewed configuration.", false,
	},
	{
		PseudoLocalesInProduction, "PSEUDO_LOCALES_IN_PRODUCTION", SeverityError, "Release carries pseudo-locales",
		"The release supports the pseudo-locales en-XA or ar-XB, which are for development, so it cannot be promoted into a production environment (I18N-002).",
		"Publish the release again from a build without pseudo-locales.", false,
	},

	// Runtime rendering and navigation.
	{
		ControlSignatureInvalid, "CONTROL_SIGNATURE_INVALID", SeverityError, "Control document signature invalid",
		"The signature of a control document does not verify against the trusted keys.",
		"Fetch the control document again; if it persists, report a possible tampering.", false,
	},
	{
		ControlDocumentExpired, "CONTROL_DOCUMENT_EXPIRED", SeverityError, "Control document expired",
		"The control document is past its expiry time.",
		"Fetch a current control document.", false,
	},
	{
		ControlRollbackRejected, "CONTROL_ROLLBACK_REJECTED", SeverityError, "Control rollback rejected",
		"The control document has an older version than the one already applied, so it was refused.",
		"Publish a control document with a higher version.", false,
	},
	{
		MandatoryUpdatePending, "MANDATORY_UPDATE_PENDING", SeverityError, "Mandatory update pending",
		"The control document requires an update that has not been applied yet.",
		"Apply the pending update.", false,
	},
	{
		ForcedRollbackApplied, "FORCED_ROLLBACK_APPLIED", SeverityWarning, "Forced rollback applied",
		"The control document forced a rollback, so the release in use was replaced.",
		"Publish a fixed release to move forward again.", false,
	},
	{
		ActionGraphSwitchedOff, "ACTION_GRAPH_SWITCHED_OFF", SeverityWarning, "Action graph switched off",
		"The control document's kill switch turns this action graph off, so it does not run (REL-060).",
		"Clear the kill switch once the problem is fixed.", false,
	},
	{
		DataSourceSwitchedOff, "DATA_SOURCE_SWITCHED_OFF", SeverityWarning, "Data source switched off",
		"The control document's kill switch turns this data source off, so it is not fetched (REL-060).",
		"Clear the kill switch once the problem is fixed.", false,
	},
	{
		FunctionSwitchedOff, "FUNCTION_SWITCHED_OFF", SeverityWarning, "Function switched off",
		"The control document's kill switch turns this function off, so it is not called (REL-060).",
		"Clear the kill switch once the problem is fixed.", false,
	},
	{
		RolloutPausedByHealthGate, "ROLLOUT_PAUSED_BY_HEALTH_GATE", SeverityError, "Rollout paused by a health gate",
		"A health gate of the rollout failed, so the rollout stopped advancing.",
		"Investigate the failing health signal, then resume or roll back.", false,
	},
	{
		RolloutRolledBack, "ROLLOUT_ROLLED_BACK", SeverityError, "Rollout rolled back",
		"The rollout was rolled back, by a health gate or by a person.",
		"Publish a corrected release and start a new rollout.", false,
	},
	{
		TargetingRuleInvalid, "TARGETING_RULE_INVALID", SeverityError, "Targeting rule invalid",
		"A targeting rule is malformed or uses an attribute or operator that is not defined.",
		"Correct the targeting rule.", false,
	},
	{
		ScheduleOverlapsRollout, "SCHEDULE_OVERLAPS_ROLLOUT", SeverityError, "Schedule overlaps another rollout",
		"The schedule overlaps the schedule of another rollout in the same scope.",
		"Choose a time that does not overlap another rollout.", false,
	},
	{
		ShortCodeUnavailable, "SHORT_CODE_UNAVAILABLE", SeverityError, "Short code not in service",
		"The dialled short code is not registered, its ownership is not proven, or an administrator has not approved it (USSD-012).",
		"Register the code, finish its proof of ownership and have an installation administrator approve it.", false,
	},
	{
		RouteTargetInvalid, "ROUTE_TARGET_INVALID", SeverityError, "Short-code route invalid",
		"A route points at something a short code cannot open: a plugin without its app, a page that is excluded from USSD, or an app of another organisation (USSD-013).",
		"Point the root code at an app or at the organisation's menu, and sub-codes at a plugin or page of that app.", false,
	},
	{
		GatewayNotAuthenticated, "GATEWAY_NOT_AUTHENTICATED", SeverityError, "Gateway connection not authenticated",
		"A gateway request came from an address outside the allowlist, without the configured client certificate, or with a missing, wrong or expired signature (USSD-011).",
		"Compare the adapter's certificate, signature and address settings with those the operator uses.", false,
	},
	{
		AdapterCapabilityMissing, "ADAPTER_CAPABILITY_MISSING", SeverityError, "Adapter capability missing",
		"The active adapter of the short code does not support what was asked of it, such as push, SMS or a SIM-swap query (USSD-002).",
		"Use an adapter that supports it, or switch the feature off for the app.", false,
	},
	{
		ShortCodeProviderMissing, "SHORT_CODE_PROVIDER_MISSING", SeverityError, "No active provider for the short code",
		"The short code has no active gateway adapter (USSD-010).",
		"Activate an adapter for the short code.", false,
	},
	{
		ShortCodeConflict, "SHORT_CODE_CONFLICT", SeverityError, "Short code already registered",
		"Another organisation of the installation, or another adapter, already holds the short code (USSD-012).",
		"Ask an installation administrator who holds the code.", false,
	},
	{
		BackgroundSyncFailed, "BACKGROUND_SYNC_FAILED", SeverityError, "Background sync failed",
		"A sync that the operating system started in the background could not complete: the server was unreachable, a download failed, or the time the system grants a background task ran out (SYN-014). The cause is in the error's details.",
		"The device keeps its current release and the next foreground start or background run tries again; check the device's connectivity and the server's health.", false,
	},
	{
		BackgroundSyncNotConfigured, "BACKGROUND_SYNC_NOT_CONFIGURED", SeverityError, "Background sync not configured",
		"The app asked for a background sync but the host app did not declare the platform task, such as the iOS background task identifier or the Android work request, that the system needs to start it (SYN-014).",
		"Declare the background task in the host app as the runtime's integration guide describes, or turn background sync off in the app's sync settings.", false,
	},
	{
		BackgroundSyncConstraints, "BACKGROUND_SYNC_CONSTRAINTS_UNMET", SeverityWarning, "Background sync constraints not met",
		"A background sync was skipped because a constraint of the app's sync settings did not hold, such as an unmetered network, charging, or battery not low (SYN-014).",
		"Nothing to change: the sync runs when the constraints hold; relax the constraints in the app's sync settings if it runs too rarely.", false,
	},
	{
		StagedReleaseRejected, "STAGED_RELEASE_VERIFICATION_FAILED", SeverityError, "Staged release verification failed",
		"A release downloaded in the background failed verification, so it was discarded and not staged for the next start: a signature, hash or size did not match (SYN-014, SEC-052).",
		"Nothing to change in the app: the active release stays; sync again, and check the CDN or proxy if it persists.", false,
	},
	{
		NodeBuildFailed, "NODE_BUILD_FAILED", SeverityError, "Build error in node",
		"Building, laying out or painting a node failed, or a value it needs could not be decoded or evaluated. The page's error boundary rendered its fallback (RT-020). A PluxView that expands in unbounded constraints shows its fallback with it too (NAV-004).",
		"Look up the node path in the report and fix the page; the source map of a development bundle names the document location.", false,
	},
	{
		PropValueInvalid, "PROP_VALUE_INVALID", SeverityWarning, "Prop value not usable",
		"A prop's value could not be decoded as its type, or its binding failed to evaluate. The prop took its declared default and the node rendered (ADR-0031).",
		"Look up the node path in the report and fix the value or the expression; the source map of a development bundle names the document location.", false,
	},
	{
		UnknownWidget, "UNKNOWN_WIDGET", SeverityError, "Unknown widget type",
		"A node names a widget type this runtime does not know. A neutral placeholder is shown instead (WGT-014).",
		"Raise the app's minimum runtime version for the widget, or update the host app to a newer runtime.", false,
	},
	{
		ActionsNotAvailable, "ACTIONS_NOT_AVAILABLE", SeverityWarning, "Actions not available in this runtime",
		"A step names an action, or a graph declares an option (a concurrency policy other than drop, a retry, a detached run), that this runtime does not run; the step fails with this error, which its onError can handle, and the option is ignored (ADR-0039). An exposed app state entry that declares a persistence is kept in memory until P5, and reported with it once in debug builds (ADR-0023).",
		"Raise the app's minimum runtime version to one that runs the action, or handle the error; the action reference page says which phase delivers each action.", false,
	},
	{
		PluginDisabled, "PLUGIN_DISABLED", SeverityWarning, "Plugin switched off",
		"The release's control switches turn the plugin off (kill switch), so every route into it shows its fallback page (RT-022).",
		"Turn the switch off in the release's channel controls once the problem is fixed.", false,
	},
	{
		RouteNotFound, "ROUTE_NOT_FOUND", SeverityError, "Route not found",
		"A navigation, a deep link or a PluxView names a route that is neither a page of the active release nor a registered native route, and for a PluxView no exported component has that key either. The app's not-found page is shown instead (NAV-011).",
		"Check the route name, publish the page that should answer it, or register the native route in PluxConfig.", false,
	},
	{
		RouteParametersInvalid, "ROUTE_PARAMETERS_INVALID", SeverityError, "Invalid route parameters",
		"A route was entered with a parameter missing, unknown or of the wrong type for the page's declaration. The page's error fallback is shown instead of the page (NAV-007).",
		"Pass every required parameter with the declared type; a deep link's or push payload's values must convert to the parameter types.", false,
	},
	{
		NavigationRefused, "NAVIGATION_REFUSED", SeverityWarning, "Navigation refused",
		"A route guard refused entry, because its graph decided on the fallback or failed and the guard failed closed (NAV-009); or the navigation needs what the screen does not have, such as a switchTab with no enclosing shell holding the tab, or a pop with nothing to pop (NAV-005).",
		"If the refusal is unexpected, check the guard's condition and the state it reads, such as the auth delegate, flags or the device's assurance level, or where the page is shown.", false,
	},
	{
		DeepLinkUnmapped, "DEEP_LINK_UNMAPPED", SeverityWarning, "Deep link not mapped",
		"A deep link or push payload names a host, scheme or path that the app's navigation.deepLinks do not map to a route, so nothing was opened (NAV-008).",
		"Add a path pattern for the link to navigation.deepLinks, or link to https://<host>/p/<route-name>, which always resolves.", false,
	},
	{
		NativeRouteNotRegistered, "NATIVE_ROUTE_NOT_REGISTERED", SeverityError, "Native route not registered",
		"A plugin navigated to a native route that the host app did not register in PluxConfig or expose through its router (NAV-002, HST-031).",
		"Register the route in the host app, or run plux native scan and sync so publishing checks the route against the host build (WGT-032).", false,
	},
	{
		NativeSlotNotRegistered, "NATIVE_SLOT_NOT_REGISTERED", SeverityError, "Native slot not registered",
		"A page places a native slot widget that the host app did not register in PluxConfig.nativeSlots. The page's error boundary shows a placeholder instead (WGT-033).",
		"Register the slot's builder in the host app, or run plux native scan and sync so publishing checks the slot against the host build (WGT-032).", false,
	},
	{
		NativeActionNotRegistered, "NATIVE_ACTION_NOT_REGISTERED", SeverityError, "Custom action not registered",
		"A callNative step names a custom action that the host app did not register in PluxConfig.nativeActions; the step fails and its onError handler runs (ACT-060).",
		"Register the action in the host app, or run plux native scan and sync so publishing checks the action against the host build (WGT-032).", false,
	},
	{
		ExposedStateTypeMismatch, "EXPOSED_STATE_TYPE_MISMATCH", SeverityError, "Exposed state written with the wrong type",
		"Native code wrote a value to an exposed state entry whose declared type the value does not have, read, wrote or watched a name the app does not expose, or wrote before a release was active; the write is refused and the entry keeps its value (STA-030, HST-021).",
		"Write a value of the entry's declared type; plux codegen generates typed accessors that make this a compile error.", false,
	},
	{
		UserContextInvalid, "USER_CONTEXT_INVALID", SeverityWarning, "User context attribute ignored",
		"Plux.setUserContext was given an attribute the app's userContext does not declare, or one whose text does not convert to its declared type; the attribute is left out of user.<name>, which reads as null (HST-011).",
		"Pass only the attributes the app declares, each as the text of its declared type: true or false, a number, a decimal, an ISO 8601 date, or an enum member.", false,
	},
	{
		HostCodeFailed, "HOST_CODE_FAILED", SeverityError, "Host code failed",
		"A custom action's handler, a native route's parameter conversion or screen, or a native slot's builder registered by the host app threw; the step fails, or the page shows its error fallback, and nothing reaches the plugin as a crash (ACT-060, NAV-002, WGT-033).",
		"Fix the host's handler, conversion or builder; the report names the action, route or slot and only the exception's type, never its message.", false,
	},
	{
		AnimationUnknown, "ANIMATION_UNKNOWN", SeverityError, "Unknown animation",
		"An action names a timeline the page does not own, or runs on a page without timelines (ANI-002).",
		"Name a timeline declared in the page's animations.", false,
	},
	{
		AnimationCommandInvalid, "ANIMATION_COMMAND_INVALID", SeverityError, "Invalid animation command",
		"controlAnimation was given a command it cannot run, such as seek without a position (ANI-002).",
		"Pass the position, in milliseconds, with seek.", false,
	},
	{
		AnimationTimelineBroken, "ANIMATION_TIMELINE_BROKEN", SeverityError, "Timeline cannot play",
		"A timeline of the bundle uses a curve, prop or value this runtime cannot play; the timeline does not run and the nodes keep their static values (ANI-002).",
		"Rebuild the bundle with a compiler of this runtime's generation.", false,
	},
	{
		AnimationAssetFailed, "ANIMATION_ASSET_FAILED", SeverityError, "Lottie or Rive asset failed",
		"A Lottie or Rive widget could not load or play its asset: the file is missing, malformed or not what the widget expects (ANI-005).",
		"Check the asset and its media type; the widget shows nothing in its place.", false,
	},
	// Runtime localisation and widget packages.
	{
		LocaleNotInRelease, "LOCALE_NOT_IN_RELEASE", SeverityError, "Locale not in release",
		"The app asked to switch to a locale that the current release does not contain, so the locale was not changed (I18N-005).",
		"Set a locale from the release's list, or check the locale list the release publishes.", false,
	},
	{
		TranslationFallback, "TRANSLATION_FALLBACK", SeverityWarning, "Translation fell back to source",
		"A text had no translation in the current locale and the source text was shown instead (I18N-006).",
		"Add the translation for the locale in Studio and publish a new release.", false,
	},
	{
		MessageFormatFailed, "MESSAGE_FORMAT_FAILED", SeverityError, "Message could not be formatted",
		"A translated message could not be formatted with its arguments at run time, so the source text or an empty string is shown (I18N-001).",
		"Check the message and the argument values; the error's details name the argument.", false,
	},
	{
		WidgetPackageMissing, "WIDGET_PACKAGE_MISSING", SeverityError, "Widget package not registered",
		"A widget comes from an optional package that is not registered in this app, so the widget is not built (RT-060).",
		"Register the package in the host app, or remove the widget from the page.", false,
	},
	{
		TextSessionUnknown, "TEXT_SESSION_UNKNOWN", SeverityError, "Text session unknown or expired",
		"A step arrived for a session that does not exist, has ended or has expired (CHN-012).",
		"Dial the code again to start a new session.", false,
	},
	{
		TextSessionStateUnavailable, "TEXT_SESSION_STATE_UNAVAILABLE", SeverityError, "Text session state unavailable",
		"The state a session needs is not available, so the session ended instead of continuing with one that may be wrong. The session state could not be read or written (CHN-012), or the server runtime lacks a verified release state or its keys, because the api role is away or refuses the runtime (USSD-034).",
		"Check the shared cache, that the runtime reaches the api role, and that it is enrolled and not revoked; the user starts a new session.", false,
	},
	{
		TextReleaseUnavailable, "TEXT_RELEASE_UNAVAILABLE", SeverityError, "Release not available to the text channel",
		"The server runtime has no verified release it can execute for this app and environment (CHN-010).",
		"Check that a release is published, that the runtime is enrolled for the app, and that it supports the release's channel features.", false,
	},
	{
		TextSessionReplaced, "TEXT_SESSION_REPLACED", SeverityInfo, "Text session replaced by a newer one",
		"The same person started another session with the app, so the older one ended (CHN-031).",
		"Continue in the newer session.", false,
	},
	{
		ChannelElementRefused, "CHANNEL_ELEMENT_REFUSED", SeverityError, "Blocked element reached on a text channel",
		"The executor reached an element that a text channel cannot run (CHN-005).",
		"Publish the plugin again; the compiler reports the element and its fixes.", false,
	},
	{
		ResponseBudgetExceeded, "RESPONSE_BUDGET_EXCEEDED", SeverityError, "Response budget exceeded",
		"The screen was not ready within the time the channel allows, and the app's slow-call policy ended the session (CHN-020).",
		"Make the called API faster, or choose the policy that reports the result by SMS.", false,
	},
	{
		StepBudgetExceeded, "STEP_BUDGET_EXCEEDED", SeverityError, "Step budget exceeded",
		"One key press ran more action steps than the limit ussd.stepsPerKeypress allows (CHN-011).",
		"Shorten the action graph, or move the work into a function.", false,
	},
	{
		ChannelOverloaded, "CHANNEL_OVERLOADED", SeverityError, "Channel overloaded",
		"A rate or connection limit of the channel was reached, so the new session ended with a short message (USSD-040).",
		"Try again later; an administrator can raise the limit or add instances.", false,
	},
	{
		ActionTimeout, "ACTION_TIMEOUT", SeverityError, "Action timed out",
		"A step or its run took longer than the limits action.stepTimeout or action.runTimeout, or the step's own timeoutMs, allow; time spent waiting for the user in a dialog or bottom sheet does not count (ACT-005, ADR-0039).",
		"Handle the error with the step's onError, or make the work shorter; an installation may raise the limits within their maximums.", false,
	},
	{
		ActionStepLimitExceeded, "ACTION_STEP_LIMIT_EXCEEDED", SeverityError, "Step limit exceeded",
		"A run executed more steps than the limit action.stepsPerRun allows, and was stopped (ACT-005, ADR-0039).",
		"Shorten the graph, or move repeated work into a flow.", false,
	},
	{
		ActionValueInvalid, "ACTION_VALUE_INVALID", SeverityError, "Action value of the wrong type",
		"A step's input, output or result does not have the type its action, page or graph declares, or a binding of an input could not be evaluated; the step fails with a validation error (ADR-0039).",
		"Check the bindings of the step's inputs and the values the host passes or returns.", false,
	},
	{
		ActionCustomError, "ACTION_CUSTOM_ERROR", SeverityError, "Run failed with a custom error",
		"A stop step ended the run with a custom error code, and no onError handled it (ADR-0039).",
		"Handle the error with an onError edge, or check why the graph stops with it; the message carries its code.", false,
	},
	{
		ActionCancelled, "ACTION_CANCELLED", SeverityInfo, "Action run cancelled",
		"A run, or a branch of a parallel step, was cancelled: its page or component was disposed, a restart policy started a newer run, or another branch of the parallel step failed (ACT-003, ACT-004). Cancellation ends the run; it is never routed to an error handler.",
		"Nothing to fix when the owner went away. Mark the handler detached when its run must outlive its page.", false,
	},
	{
		ForEachLimitExceeded, "ACTION_FOREACH_LIMIT_EXCEEDED", SeverityError, "forEach item limit exceeded",
		"A forEach step was given more items than the limit action.forEachItems allows; the step fails before its body runs (ACT-005).",
		"Iterate over fewer items, for example a page of them, or raise the limit within its maximum.", false,
	},
	{
		FlowNotFound, "FLOW_NOT_FOUND", SeverityError, "Flow not found",
		"A callFlow step names a flow the active release does not hold, or a flow of another plugin that is not exported in that plugin's active version (ACT-061).",
		"Publish the plugin that declares the flow, export it, or handle the error with the step's onError.", false,
	},
	{
		ErrorHandlerFailed, "ERROR_HANDLER_FAILED", SeverityError, "Error handler failed",
		"A page, plugin or app error handler failed while handling a run's error; its failure is reported and the original error goes on to the next handler (ACT-020).",
		"Fix the error handler's graph; the report names the handler's owner and its own error code.", false,
	},
	{
		ActionQueueFull, "ACTION_QUEUE_FULL", SeverityWarning, "Action queue full",
		"A handler with the queue policy was triggered while it already held as many waiting triggers as the limit action.queueLength allows; the trigger was dropped (ACT-003).",
		"Use the drop, restart or debounce policy for triggers that come faster than their runs finish, or raise the limit within its maximum.", false,
	},
	{
		DataDomainBlocked, "DATA_DOMAIN_BLOCKED", SeverityError, "Request to an undeclared domain blocked",
		"A data source or operation was about to send a request to a host the plugin does not declare in capabilities.networkDomains, or over a scheme other than HTTPS. The request never left the device, and the attempt is reported (DAT-030, SEC-080).",
		"Declare the domain in the plugin's capabilities, or correct the base URL of the environment.", false,
	},
	{
		DataNetworkFailed, "DATA_NETWORK_FAILED", SeverityError, "Network request failed",
		"A data request could not be completed: the device is offline, the connection failed or was reset. The step's error has the kind network (DAT-001).",
		"Handle the error with onError, show the source's error state, or retry when the network returns.", false,
	},
	{
		DataHTTPError, "DATA_HTTP_ERROR", SeverityError, "Request answered with an error status",
		"The server answered a data request with a status outside 2xx. The step's error has the kind http and carries the status, never the response body (DAT-001, SCH-012).",
		"Handle the error with onError; check the request against the API.", false,
	},
	{
		DataRequestTimeout, "DATA_REQUEST_TIMEOUT", SeverityError, "Data request timed out",
		"A data request took longer than the limit data.requestTimeout. The step's error has the kind timeout (DAT-001).",
		"Handle the error with onError, or ask the API owner why it is slow; an installation may raise the limit within its maximum.", false,
	},
	{
		DataMappingFailed, "DATA_MAPPING_FAILED", SeverityError, "Response does not match its declared type",
		"A response is not JSON, its selector finds nothing, a value does not have the type the source or operation declares, or the transform failed. The step's error has the kind validation and names the path, never the value (DAT-004).",
		"Correct the selector, the declared types or the transform, or ask the API owner about the response.", false,
	},
	{
		DataSizeExceeded, "DATA_SIZE_EXCEEDED", SeverityError, "Request or response too large",
		"A data request's body is larger than data.requestSize, or its response larger than data.responseSize; the transfer is stopped (LIM-004).",
		"Request less data, for example with pagination, or raise the limit within its maximum.", false,
	},
	{
		DataGraphQLError, "DATA_GRAPHQL_ERROR", SeverityError, "GraphQL request failed",
		"A GraphQL response carried errors and no data. The step's error has the kind http; the GraphQL messages are not reported, since they may echo user data (DAT-001, SCH-012).",
		"Check the GraphQL document and its variables against the schema.", false,
	},
	{
		DataUnauthorised, "DATA_UNAUTHORISED", SeverityError, "Request unauthorised",
		"A data request that sends the auth delegate's token was answered with 401 again after one refresh, or no token was available. The step's error has the kind http (HST-010).",
		"Sign the user in again through the host app; check the auth delegate's refresh.", false,
	},
	{
		DataSourceUnavailable, "DATA_SOURCE_UNAVAILABLE", SeverityError, "Data source unavailable",
		"A step or binding names a data source or operation this release does not declare, the source has no base URL for the current environment, or its kind is one this runtime does not load yet (DAT-001, DAT-003).",
		"Declare the source and a base URL for every environment, or raise the app's minimum runtime version to one that loads its kind.", false,
	},
	{
		DataCacheUnavailable, "DATA_CACHE_UNAVAILABLE", SeverityWarning, "Response cache unavailable",
		"The response cache could not be read or written, or its encryption key could not be obtained; the request goes to the network as with networkOnly, and nothing is stored in the clear (DAT-010, LIM-004).",
		"Check the device's free storage and the key provider; the runtime keeps working without the cache.", false,
	},
	{
		DataStreamFailed, "DATA_STREAM_FAILED", SeverityError, "Stream failed",
		"A stream ended and will not reconnect: the server refused the connection for good (a client error), the stream's protocol was violated, or a GraphQL subscription reported an error. Network failures and server errors are not this error: they reconnect with backoff (DAT-012).",
		"Check the stream's URL, parameters and the user's access; subscribe again after correcting the cause.", false,
	},
	{
		DataStreamMessageTooLarge, "DATA_STREAM_MESSAGE_TOO_LARGE", SeverityError, "Stream message too large",
		"A message of a stream is larger than data.streamMessageSize; the stream is closed (DAT-012, LIM-004).",
		"Make the server send smaller messages, or raise data.streamMessageSize for the app.", false,
	},
	{
		DataStreamLimit, "DATA_STREAM_LIMIT", SeverityError, "Too many open streams",
		"A subscription would open more streams than data.streamsOpen allows; it is refused and the open streams stay (DAT-012, LIM-004).",
		"Unsubscribe from a stream first, or raise data.streamsOpen for the app.", false,
	},
	{
		DataOutboxFull, "DATA_OUTBOX_FULL", SeverityError, "Outbox full",
		"An offline mutation could not be queued because the outbox holds data.outboxEntries entries or data.outboxBytes bytes; the mutation is refused with a custom error and nothing is queued (DAT-020, LIM-004).",
		"Wait until connectivity returns and the outbox drains, or raise the limits for the app.", false,
	},
	{
		DataOutboxUnavailable, "DATA_OUTBOX_UNAVAILABLE", SeverityError, "Outbox unavailable",
		"The outbox could not be read or written, or its encryption key could not be obtained, so an offline mutation is refused rather than stored in the clear (DAT-020).",
		"Check the device's free storage and secure storage; the mutation can be repeated.", false,
	},
	{
		DataOutboxConflict, "DATA_OUTBOX_CONFLICT", SeverityWarning, "Outbox replay conflict",
		"A queued mutation was answered 409 or 412 when it was replayed: the server's state changed meanwhile. The entry is removed and the data source's conflict event runs, so the graph can reconcile (DAT-020).",
		"Handle the conflict trigger of the data source: reload the data and ask the user, or apply the change again.", false,
	},
	{
		DataOutboxRejected, "DATA_OUTBOX_REJECTED", SeverityWarning, "Outbox replay rejected",
		"A queued mutation was answered with a client error other than a conflict when it was replayed, so it can never succeed. The entry is removed and the data source's failure event runs (DAT-020).",
		"Handle the failure trigger of the data source: undo the optimistic change and tell the user.", false,
	},
	{
		DataTransferTooLarge, "DATA_TRANSFER_TOO_LARGE", SeverityError, "Transfer too large",
		"An upload's file, or a download's declared or received length, is larger than data.uploadSize or data.downloadSize; the transfer is refused or stopped and a partial download is removed (DAT-031, LIM-004).",
		"Choose a smaller file, or raise the limit for the app.", false,
	},
	{
		DataTransferFileFailed, "DATA_TRANSFER_FILE_FAILED", SeverityError, "Transfer file unavailable",
		"The file to upload does not exist or cannot be read, or the name a download is saved under is not a plain file name or cannot be written in the runtime's directory (DAT-031).",
		"Give an existing file, and a download a plain name without directories.", false,
	},

	// Local database.
	{
		DBMigrationFailed, "DB_MIGRATION_FAILED", SeverityError, "Collection migration failed",
		"A collection could not be taken to the release's schema: no plan covers a field that changed, or the database refused a step. The migration was rolled back and the collection stays at its previous version, which actions on it cannot use until the next release or launch (DB-005).",
		"Publish a release whose migration plan covers the change, and check the device's free storage.", false,
	},
	{
		DBUnavailable, "DB_UNAVAILABLE", SeverityError, "Local database unavailable",
		"A plugin uses a local collection but the app has no database adapter that stores collections: add plux_db_drift or supply PluxConfig.databaseAdapter (DB-001, DB-003).",
		"Add the plux_db_drift package to the host app and pass its adapter in PluxConfig.databaseAdapter.", false,
	},
	{
		DBEncryptionRequired, "DB_ENCRYPTION_REQUIRED", SeverityError, "Encrypted database required",
		"The app's security profile is strict or maximum, and the database adapter cannot guarantee that the database is encrypted at rest; it is refused and no collection is opened (DB-002).",
		"Open the database with a SQLCipher key, or use a lower security profile if the data does not need it.", false,
	},
	{
		DBRecordInvalid, "DB_RECORD_INVALID", SeverityError, "Record does not fit its collection",
		"A record has a field the collection does not declare, a value of the wrong type, or misses a field that is not nullable or the primary key (DB-004, DB-006).",
		"Give the record the collection's fields with values of their declared types.", false,
	},
	{
		DBRecordNotFound, "DB_RECORD_NOT_FOUND", SeverityError, "Record not found",
		"dbUpdate named a key that no record of the collection has (DB-006).",
		"Use dbUpsert to create the record when it may be missing, or handle the step's error.", false,
	},
	{
		DBKeyConflict, "DB_KEY_CONFLICT", SeverityError, "Record key already exists",
		"dbInsert named a key that another record of the collection already has (DB-006).",
		"Use dbUpsert to replace the record, or choose another key.", false,
	},
	{
		DBQueryInvalid, "DB_QUERY_INVALID", SeverityError, "Invalid database query",
		"A query sorts by a field the collection does not declare, has a negative limit or offset, or its condition cannot be evaluated (DB-006).",
		"Sort by a declared field and give a non-negative limit and offset.", false,
	},
	{
		DBLimitExceeded, "DB_LIMIT_EXCEEDED", SeverityError, "Local database over its limit",
		"A write would exceed db.recordBytes, db.collectionRecords or db.kvBytes; nothing is written (LIM-001, LIM-004).",
		"Store less, delete records, or raise the limit for the app.", false,
	},
	{
		DBStoreFailed, "DB_STORE_FAILED", SeverityError, "Local database failed",
		"The database or its file could not be read or written, or its key could not be obtained from secure storage (DB-001, DB-007).",
		"Check the device's free storage and the platform's secure storage; the message names the operation, never a value.", false,
	},
	{
		DBCollectionUnknown, "DB_COLLECTION_UNKNOWN", SeverityError, "Unknown or inaccessible collection",
		"A step names a collection that the active release does not declare for the calling plugin or the app. Another plugin's private collection is never reachable (DB-004).",
		"Declare the collection in the plugin or the app document.", false,
	},
	{
		DBValueTypeMismatch, "DB_VALUE_TYPE_MISMATCH", SeverityError, "Key-value entry of another type",
		"kvSet wrote a value whose JSON type differs from the type the first kvSet fixed for the key within the plugin (DB-009).",
		"Write values of one type per key, or remove the key first with kvRemove.", false,
	},
	{
		StateWriteTypeMismatch, "STATE_WRITE_TYPE_MISMATCH", SeverityError, "State written with a value of the wrong type",
		"A state write received a value from outside the bundle (an API response, a custom action, the host) that does not have the entry's declared type; the step fails with a validation error and the entry keeps its value (STA-002).",
		"Map the value to the declared type before writing it, or handle the step's error with onError.", false,
	},
	{
		StateWriteRefused, "STATE_WRITE_REFUSED", SeverityError, "State write refused",
		"A state write names a path its scope does not have or a computed entry, or patches an entry that is not an object; the step fails and nothing changes (STA-001, STA-004).",
		"Check the path against the entries the page, component, plugin, app or run declares; the compiler reports this for literal paths (PLX-1140, PLX-1141).", false,
	},
	{
		StateStoreUnavailable, "STATE_STORE_UNAVAILABLE", SeverityWarning, "State store unavailable",
		"The runtime could not open or write its local state store, or could not obtain the store's key from the platform's secure storage; session, persisted and secure entries are kept in memory until the store works again (STA-003).",
		"Check the device's free space and the platform's secure storage; the message names the failing operation, never a value.", false,
	},
	{
		StateStoreCorrupt, "STATE_STORE_CORRUPT", SeverityError, "State store failed authentication",
		"The local state store did not decrypt under its key: it was altered, truncated or written by another installation. It is discarded, and every stored entry starts from its default (STA-003).",
		"Nothing to fix in the app; if it repeats, check the device for tampering with the app's storage.", false,
	},
	{
		StateMigrationFailed, "STATE_MIGRATION_FAILED", SeverityWarning, "Stored state could not be migrated",
		"A stored value had neither the entry's type nor the type its migration reads, or the migration failed; the entry starts from its default (STA-040).",
		"Declare a migration from the previous type, and check that it handles every stored value.", false,
	},
	{
		StateLimitExceeded, "STATE_LIMIT_EXCEEDED", SeverityError, "Stored state over its limit",
		"The values to store exceed state.persistedBytes or state.secureBytes; the write takes effect in memory but is not stored, so it is lost when the app is closed (LIM-001, LIM-004).",
		"Store less, for example by keeping large data in a local collection, or raise the limit for the app.", false,
	},
	{
		HostEventRefused, "HOST_EVENT_REFUSED", SeverityError, "Host event refused",
		"Plux.sendEvent named an event the app does not declare for the host to send (direction toPlux or both), or a payload without the event's fields and types; nothing runs (HST-013).",
		"Declare the event in the app's hostEvents with the direction toPlux or both; plux codegen generates typed senders that make this a compile error.", false,
	},
	{
		FormInvalid, "FORM_INVALID", SeverityError, "Form invalid",
		"submitForm validated a form and at least one field is invalid; the step fails with a validation error naming the fields, every field is marked touched, and the field errors are in the form's state (STA-020).",
		"Show the form's errors, and handle the step's error with onError where the run should go on.", false,
	},
	{
		FormNotInScope, "FORM_NOT_IN_SCOPE", SeverityError, "Form not in scope",
		"A form action named a form that neither the component nor the page where the run started declares, for example from a lifecycle run that has no form state (STA-020).",
		"Run the form action from a handler of the page or component that declares the form.", false,
	},
	{
		FormAsyncValidatorFailed, "FORM_ASYNC_VALIDATOR_FAILED", SeverityWarning, "Asynchronous validator failed",
		"An asynchronous validator's graph failed, for example because the server could not be reached; the field is shown as not checked and the form is invalid until a check succeeds (STA-020).",
		"Handle the graph's errors with onError and return a message, or let the user retry by editing the field.", false,
	},

	// Actions: device and feedback.
	{
		DeviceCapabilityBlocked, "DEVICE_CAPABILITY_BLOCKED", SeverityError, "Device operation blocked",
		"A step ran a device action whose device API the plugin does not declare, or that the host narrowed away with PluxConfig.allowedCapabilities. The step failed with a permission error and nothing reached the device (SEC-080).",
		"Declare the device API in the plugin's capabilities and in the app's approved set, or allow it in the host's allowedCapabilities.", false,
	},
	{
		DevicePackageMissing, "DEVICE_PACKAGE_MISSING", SeverityError, "Device package not installed",
		"A step ran a device action whose optional package, such as plux_media, plux_scanner or plux_location, the host app did not register in PluxConfig.devicePackages (RT-060).",
		"Add the package to the host app and pass it in PluxConfig.devicePackages.", false,
	},
	{
		DevicePermissionDenied, "DEVICE_PERMISSION_DENIED", SeverityError, "Device permission denied",
		"The user, or the platform's policy, denied the permission a device action needs, such as the camera or location.",
		"Run requestPermission first and take its denied branch to explain what the feature needs; the user can grant the permission in the system settings.", false,
	},
	{
		DeviceUnavailable, "DEVICE_UNAVAILABLE", SeverityError, "Device feature unavailable",
		"The platform could not perform the device operation: the device has no such hardware, the service is switched off, or the platform call failed.",
		"Check that the device supports the feature and that its service, such as location, is on.", false,
	},
	{
		OpenURLBlocked, "OPEN_URL_BLOCKED", SeverityError, "openUrl blocked",
		"An openUrl step named a URL that is not HTTPS on a domain the plugin declares, nor a deep link of the app, or the platform could not open it (SEC-080).",
		"Declare the domain in the plugin's capabilities, or use a deep link of the app.", false,
	},
	{
		ClipboardBlocked, "CLIPBOARD_BLOCKED", SeverityError, "Clipboard write blocked",
		"A copyToClipboard step ran on a page marked secure, or copied more text than device.clipboardChars allows, so nothing was copied (SEC-090).",
		"Do not copy from secure pages, or shorten the text.", false,
	},

	// Actions: typed host events.
	{
		HostEventPayloadInvalid, "HOST_EVENT_PAYLOAD_INVALID", SeverityError, "Host event payload invalid",
		"The payload of Plux.sendEvent lacks a field the app's hostEvents declaration requires, has a field it does not declare, or has a value that does not fit the field's type; nothing runs (HST-013).",
		"Send the declared fields with values of their types; plux codegen generates typed senders that make this a compile error.", false,
	},

	// Security.
	{
		UserDataDelegateFailed, "USER_DATA_DELEGATE_FAILED", SeverityError, "Storage delegate failed",
		"The institution's storage delegate did not answer in time, or its reply does not follow the contract (CHN-017).",
		"Check the delegate's address, certificate and logs, and run its contract test.", false,
	},
	{
		UserDataConflict, "USER_DATA_CONFLICT", SeverityError, "User data changed meanwhile",
		"The record was changed after it was read, so the write was refused (CHN-031).",
		"Read the record again and repeat the change.", false,
	},
	{
		UserDataQuotaExceeded, "USER_DATA_QUOTA_EXCEEDED", SeverityError, "User-data quota exceeded",
		"The write would exceed the size or record limits of the user-data store (CHN-016).",
		"Store less, delete old records, or raise the limit.", false,
	},
	{
		UserDataModeUnset, "USER_DATA_MODE_UNSET", SeverityError, "No user-data store for the app",
		"A storage action ran on a text channel of an app without a user-data store (CHN-015).",
		"Choose the store mode in the app's channel settings.", false,
	},
	{
		AttestationFailed, "ATTESTATION_FAILED", SeverityError, "Device attestation failed",
		"The platform attestation presented at registration or re-attestation did not verify against the trusted roots, the challenge or the app identity (SEC-002, SEC-003, SEC-004, SEC-005).",
		"Attest again on a genuine device with the official app build.", false,
	},
	{
		AssuranceInsufficient, "ASSURANCE_INSUFFICIENT", SeverityError, "Device assurance insufficient",
		"The device's attested assurance level is lower than the level this call or data source requires (SEC-007).",
		"Use a device that reaches the required assurance level, or ask an administrator to lower the requirement.", false,
	},
	{
		KeyNotHardwareBacked, "KEY_NOT_HARDWARE_BACKED", SeverityError, "Key not hardware-backed",
		"The device key was not generated in hardware-backed storage, which this installation requires (SEC-001).",
		"Register from a device with a secure element or trusted execution environment.", false,
	},
	{
		DevProviderInProduction, "DEV_PROVIDER_IN_PRODUCTION", SeverityError, "Development attestation provider in production",
		"A registration used the development attestation provider on an installation running in production mode (SEC-008).",
		"Register with the platform attestation provider, or run the installation in development mode.", false,
	},
	{
		RegistrationChallengeInvalid, "REGISTRATION_CHALLENGE_INVALID", SeverityError, "Registration challenge invalid",
		"The registration challenge is unknown, expired, already used or not bound to this request (SEC-005).",
		"Request a new challenge and register again.", false,
	},
	{
		DeviceRevoked, "DEVICE_REVOKED", SeverityError, "Device revoked",
		"The device registration has been revoked, so no credential for it is accepted (SEC-006).",
		"Register the device again.", false,
	},
	{
		ReattestationRequired, "REATTESTATION_REQUIRED", SeverityError, "Re-attestation required",
		"The device's attestation is older than the installation allows and must be renewed before the call proceeds (SEC-006).",
		"Attest again and repeat the call.", false,
	},
	{
		LegacyRegistrationRefused, "LEGACY_REGISTRATION_REFUSED", SeverityError, "Legacy registration refused",
		"The device-secret registration flow from Phase 2 is no longer accepted; devices must register with hardware key attestation (B17).",
		"Update the app to a runtime that registers with attestation.", false,
	},
	{
		AttestationUnavailable, "ATTESTATION_UNAVAILABLE", SeverityError, "Attestation service unavailable",
		"The platform attestation service could not be reached, so the device could not be verified (SEC-009).",
		"Try again shortly.", false,
	},
	{
		DPoPProofInvalid, "DPOP_PROOF_INVALID", SeverityError, "DPoP proof invalid",
		"The DPoP proof is malformed, wrongly signed, bound to another method or URL, or outside the accepted time window (SEC-022).",
		"Send a fresh proof signed by the device key for this request.", false,
	},
	{
		DPoPReplay, "DPOP_REPLAY", SeverityError, "DPoP proof replayed",
		"The DPoP proof identifier was already used within the replay window (SEC-022).",
		"Send a new proof with a fresh identifier.", false,
	},
	{
		DPoPNonceRequired, "DPOP_NONCE_REQUIRED", SeverityError, "DPoP nonce required",
		"The server requires a server-issued nonce in the DPoP proof and the proof carried none or a stale one (SEC-024).",
		"Repeat the call with a proof that carries the nonce the server returned.", false,
	},
	{
		TokenBindingMismatch, "TOKEN_BINDING_MISMATCH", SeverityError, "Token binding mismatch",
		"The access token is bound to a different device key than the one that signed the DPoP proof (SEC-020).",
		"Obtain a token for this device and use it with this device's key.", false,
	},
	{
		AccessTokenInvalid, "ACCESS_TOKEN_INVALID", SeverityError, "Access token invalid",
		"The access token is malformed, expired, revoked or not issued by this installation (SEC-020).",
		"Obtain a new access token.", false,
	},
	{
		ReplayCacheUnavailable, "REPLAY_CACHE_UNAVAILABLE", SeverityError, "Replay cache unavailable",
		"The replay cache could not be read or written, so the proof cannot be accepted safely (SEC-023).",
		"Try again shortly.", false,
	},
	{
		UserTokenInvalid, "USER_TOKEN_INVALID", SeverityError, "User token invalid",
		"The end-user token failed validation: its signature, issuer, audience or lifetime is wrong (SEC-026).",
		"Sign the user in again and use the new token.", false,
	},
	{
		DeviceKeyUnavailable, "DEVICE_KEY_UNAVAILABLE", SeverityError, "Device key unavailable",
		"The device's key is missing, was invalidated (for example by a new biometric enrolment or a restore onto another device), or cannot be created on this platform (SEC-001).",
		"Nothing to do: the runtime creates a new key and registers the device again; where the platform cannot create the key, the feature that needs it is unavailable.", false,
	},

	{
		CertificatePinMismatch, "CERTIFICATE_PIN_MISMATCH", SeverityError, "Certificate pin mismatch",
		"The server's certificate chain matches none of the pins the app carries, so the connection was refused (SEC-041).",
		"Check the network for interception, or update the app if the server key was rotated.", false,
	},
	{
		DevelopmentKeyInProduction, "DEVELOPMENT_KEY_IN_PRODUCTION", SeverityError, "Development key in production",
		"A bundle or update metadata is signed with a development key, which a production installation does not trust (SEC-056).",
		"Sign with a production key.", false,
	},
	{
		UpdateMetadataInvalid, "UPDATE_METADATA_INVALID", SeverityError, "Update metadata invalid",
		"The update metadata does not meet its signature threshold, carries an expired role, or has a version that is not newer than the trusted one (SEC-050).",
		"Publish metadata signed by enough current keys with a newer version and a valid expiry.", false,
	},
	{
		OutboundRequestBlocked, "OUTBOUND_REQUEST_BLOCKED", SeverityError, "Outbound request blocked",
		"A request to a user-supplied URL would have reached a private, loopback, link-local or metadata address. Those are refused unless the installation allows them explicitly (SEC-105).",
		"Use a publicly reachable address, or ask an administrator to allow the range this installation should reach.", false,
	},
	{
		AssetRejected, "ASSET_REJECTED", SeverityError, "Asset rejected by the malware scanner",
		"The installation's malware scanner found something in the uploaded file (SRV-060).",
		"Check the file on a trusted machine and upload a clean copy.", false,
	},
	{
		AssetUploadNotFound, "ASSET_UPLOAD_NOT_FOUND", SeverityError, "Asset upload not found or expired",
		"The upload session does not exist, belongs to another user, has expired after sitting idle (asset.uploadTtl), or was already finished (SRV-060).",
		"Begin a new upload and send its chunks again.", false,
	},
	{
		AssetUploadOutOfOrder, "ASSET_UPLOAD_OUT_OF_ORDER", SeverityError, "Asset chunk at the wrong offset",
		"A chunk was sent at an offset other than the number of bytes the upload has already received, so it repeats, skips or overtakes another chunk (SRV-060).",
		"Ask for the upload's progress and resume from the offset it reports.", false,
	},
	{
		AssetUploadChunkTooLarge, "ASSET_UPLOAD_CHUNK_TOO_LARGE", SeverityError, "Asset chunk too large",
		"A chunk is larger than the limit asset.uploadChunkBytes (SRV-060, LIM-001).",
		"Split the file into chunks no larger than the chunk size returned when the upload began.", false,
	},
	{
		AssetUploadTooLarge, "ASSET_UPLOAD_TOO_LARGE", SeverityError, "Asset larger than the size limit",
		"The declared size of the file is above the limit asset.fileSize (SRV-060, LIM-001).",
		"Upload a smaller file, or ask an administrator to raise the limit.", false,
	},
	{
		AssetUploadHashMismatch, "ASSET_UPLOAD_HASH_MISMATCH", SeverityError, "Uploaded asset hash mismatch",
		"The SHA-256 of the received bytes differs from the digest declared when the upload began; the upload is discarded (SRV-060).",
		"Begin a new upload and send the file again; check that the digest is of the whole file.", false,
	},
	{
		AssetUploadSizeMismatch, "ASSET_UPLOAD_SIZE_MISMATCH", SeverityError, "Uploaded asset size mismatch",
		"The upload received fewer bytes than the size declared when it began, or a chunk would go past that size (SRV-060).",
		"Send every byte of the file before finishing, and declare the file's exact size when beginning.", false,
	},
	{
		SecurityConfigHashMismatch, "SECURITY_CONFIG_HASH_MISMATCH", SeverityError, "Security configuration hash mismatch",
		"The security configuration does not hash to the value its signed manifest declares (SEC-182).",
		"Download the release again; if it persists, republish it.", false,
	},
	{
		SecurityConfigLoosensPreset, "SECURITY_CONFIG_LOOSENS_PRESET", SeverityError, "Security configuration loosens its preset",
		"The security configuration weakens a setting below what its declared preset guarantees (SEC-181).",
		"Remove the override or choose a preset that allows the setting.", false,
	},
	{
		SecurityConfigOutOfBounds, "SECURITY_CONFIG_OUT_OF_BOUNDS", SeverityError, "Security configuration out of bounds",
		"A value in the security configuration lies outside the bounds the registry allows (SEC-182).",
		"Change the value to one within the documented bounds.", false,
	},
	{
		ConfidentialKeyUnavailable, "CONFIDENTIAL_KEY_UNAVAILABLE", SeverityError, "Confidential key unavailable",
		"The device cannot obtain or use the key that unlocks confidential content: its assurance is below confidentialMinAssurance, it registered no key-agreement key, or the key does not open the content because it was wrapped for another device or release, or was altered (SEC-053).",
		"Use a device that meets the content's assurance requirements and has a key-agreement key; ask the operator to publish the release again if the key does not open it.", false,
	},
	{
		GatewayUpstreamUnknown, "GATEWAY_UPSTREAM_UNKNOWN", SeverityError, "Gateway upstream unknown",
		"The request names a gateway upstream that the app does not declare (SEC-031).",
		"Declare the upstream in the app, or use a declared one.", false,
	},
	{
		GatewayDestinationRefused, "GATEWAY_DESTINATION_REFUSED", SeverityError, "Gateway destination refused",
		"The gateway refused to forward the request, because the path, method or destination is outside what the upstream allows (SEC-031).",
		"Send a request the upstream declaration permits.", false,
	},
	{
		GatewayUpstreamFailed, "GATEWAY_UPSTREAM_FAILED", SeverityError, "Gateway upstream failed",
		"The upstream did not answer in time or answered with a failure the gateway could not pass on (SEC-031).",
		"Try again shortly.", false,
	},
	{
		DirectDataSourceRefused, "DIRECT_DATA_SOURCE_REFUSED", SeverityError, "Direct data source refused",
		"A data source with the direct route is refused on this device or app, because its security configuration requires the gateway (SEC-030).",
		"Route the data source through the gateway.", false,
	},
	{
		GatewayRateLimited, "GATEWAY_RATE_LIMITED", SeverityError, "Gateway rate limited",
		"The device sent more gateway requests per minute than gateway.requestsPerMinutePerDevice allows (SEC-031).",
		"Slow down and retry after the indicated delay.", false,
	},
	{
		BoundLocationSetByDevice, "BOUND_LOCATION_SET_BY_DEVICE", SeverityError, "Request sets a server-bound location",
		"The request sets a header, query parameter or body member that the operation binds to a server-held configuration value; only the server sets it (DAT-091).",
		"Remove the value from the request; the gateway adds it.", false,
	},
	{
		BoundValueChanged, "BOUND_VALUE_CHANGED", SeverityError, "Server-held value changed since the challenge",
		"A server-held value the user confirmed in a transaction changed before the transaction was sent, so the confirmation no longer describes it (DAT-093).",
		"Request a new challenge and confirm the transaction again; the runtime does so transparently.", false,
	},
	{
		LiveConfigStale, "LIVE_CONFIG_STALE", SeverityError, "Live configuration is stale",
		"A strict live configuration value changed after the version the call carries (DAT-096).",
		"Fetch the live configuration again and repeat the call; the runtime does so once.", false,
	},
	{
		LiveConfigUnavailable, "LIVE_CONFIG_UNAVAILABLE", SeverityError, "Live configuration unavailable",
		"A strict live configuration value was read while the device is offline or the values could not be refreshed (DAT-097).",
		"Go online and try again.", false,
	},
	{
		ConfigStoreUnavailable, "CONFIG_STORE_UNAVAILABLE", SeverityError, "Configuration store unavailable",
		"The gateway could not check the current version of the server-held configuration, so it refuses the call instead of using a value that may be stale (DAT-092).",
		"Try again shortly.", false,
	},
	{
		SCASignatureInvalid, "SCA_SIGNATURE_INVALID", SeverityError, "Strong customer authentication signature invalid",
		"The signature over the strong customer authentication challenge does not verify (SEC-027).",
		"Confirm the action again on the device.", false,
	},
	{
		SCAChallengeInvalid, "SCA_CHALLENGE_INVALID", SeverityError, "Strong customer authentication challenge invalid",
		"The challenge is unknown, expired or already used (SEC-027).",
		"Request a new challenge and confirm again.", false,
	},
	{
		SCADynamicLinkingMismatch, "SCA_DYNAMIC_LINKING_MISMATCH", SeverityError, "Authentication not linked to the request",
		"The signed challenge is not linked to the amount and payee of the request being sent (SEC-028).",
		"Confirm exactly the request that is sent.", false,
	},
	{
		TransactionRequiresGateway, "TRANSACTION_REQUIRES_GATEWAY", SeverityError, "Transaction requires the gateway",
		"A transaction-class request was sent outside the gateway, which strong customer authentication requires (SEC-032).",
		"Send the request through the gateway.", false,
	},
	{
		LiveConfigTypeMismatch, "LIVE_CONFIG_TYPE_MISMATCH", SeverityError, "Live configuration value has another type",
		"A readConfig step names the type the value must have, and the server holds the value with another type, or a decimal that does not read as one; the step fails instead of passing on a value of the wrong type (DAT-090).",
		"Change the value's type on the server, or the step's type, so that they agree.", false,
	},
	{
		ApplicationAnswerRefused, "APPLICATION_ANSWER_REFUSED", SeverityError, "Answer of the application refused",
		"The answer to a sealed call does not open with the key of this call: it was changed, belongs to another call, or did not come from the application (SEC-033).",
		"Try again; if it stays, compare the application's name, label and version with PluxApplicationSecurity.", true,
	},
	{
		KeyDocumentRefused, "KEY_DOCUMENT_REFUSED", SeverityError, "Key document refused",
		"The key document of the application is not signed by one of the two built-in roots, names another application or environment, is older than the last one, offers a weaker method, or holds no key that is still valid (SEC-034).",
		"Publish a new key document, signed by a root that the app knows, with a higher number.", true,
	},
	{
		TransportTooWeak, "TRANSPORT_TOO_WEAK", SeverityError, "Way of the call too weak",
		"A data source names a weaker transport than minimumTransport of the app or of the host allows (SEC-033).",
		"Set transport of the data source to at least the way that minimumTransport names.", false,
	},
	{
		ApplicationSecurityMissing, "APPLICATION_SECURITY_MISSING", SeverityError, "Application security not configured",
		"A data source uses a direct or sealed call, but the host app sets no PluxConfig.application (SEC-033).",
		"Set PluxConfig.application with the name, label and roots of the application.", false,
	},
	{
		ReleaseNotPermitted, "RELEASE_NOT_PERMITTED", SeverityError, "Release not permitted",
		"The application behind the gateway keeps a signed list of permitted plugin releases, and the new release holds a plugin that is not on it, or the list cannot be had or checked (SEC-036). The device keeps the release it has.",
		"Put the plugin's key and the SHA-256 of its bundle on the application's list, sign it with one of its roots, and sync again.", false,
	},
	{
		FraudReceiptUnavailable, "FRAUD_RECEIPT_UNAVAILABLE", SeverityError, "Fraud receipt unavailable",
		"The platform fraud-signal receipt that the request needs could not be obtained or is no longer valid, so the server cannot rely on it (SEC-123).",
		"Request a new receipt on the device and repeat the call.", false,
	},
	{
		ImportedKeyInvalid, "IMPORTED_KEY_INVALID", SeverityError, "Imported key invalid",
		"An externally issued private key offered for import is malformed, of an unsupported type, or does not match its declared public part, so signing refuses it (SEC-123).",
		"Export the key again from its issuer in the documented format and import it once more.", false,
	},
	{
		RASPDetection, "RASP_DETECTION", SeverityError, "Runtime tampering detected",
		"The runtime reported a tampering signal, such as a debugger, hook or modified binary, and the installation refuses the call (SEC-071).",
		"Use an unmodified app on an unmodified device.", false,
	},

	// Functions.
	{
		StepUpRequired, "STEP_UP_REQUIRED", SeverityError, "Step-up required",
		"The action needs a fresh stronger authentication than the session holds.",
		"Complete the step-up challenge and repeat the call.", false,
	},
	{
		StepUpExpired, "STEP_UP_EXPIRED", SeverityError, "Step-up expired",
		"The step-up authentication is too old for this action.",
		"Complete the step-up challenge again and repeat the call.", false,
	},
	{
		WebAuthnAssertionInvalid, "WEBAUTHN_ASSERTION_INVALID", SeverityError, "WebAuthn assertion invalid",
		"The WebAuthn assertion does not verify against the registered credential.",
		"Try again with a registered authenticator.", false,
	},
	{
		SAMLResponseInvalid, "SAML_RESPONSE_INVALID", SeverityError, "SAML response invalid",
		"The SAML response failed signature, audience, destination or time checks.",
		"Check the identity provider configuration and sign in again.", false,
	},
	{
		SAMLAssertionReplayed, "SAML_ASSERTION_REPLAYED", SeverityError, "SAML assertion replayed",
		"The SAML assertion was already used once.",
		"Start a new sign-in.", false,
	},
	{
		SCIMRequestInvalid, "SCIM_REQUEST_INVALID", SeverityError, "SCIM request invalid",
		"A SCIM request is malformed or the token that carried it is not valid.",
		"Check the request and the SCIM token.", false,
	},
	{
		SessionRevoked, "SESSION_REVOKED", SeverityError, "Session revoked",
		"The session was revoked by its owner or an administrator.",
		"Sign in again.", false,
	},
	{
		SessionIdleTimeout, "SESSION_IDLE_TIMEOUT", SeverityError, "Session idle timeout",
		"The session was idle for longer than the organisation allows.",
		"Sign in again.", false,
	},
	{
		SessionAbsoluteTimeout, "SESSION_ABSOLUTE_TIMEOUT", SeverityError, "Session absolute timeout",
		"The session reached the maximum lifetime the organisation allows.",
		"Sign in again.", false,
	},
	{
		PINRejected, "PIN_REJECTED", SeverityError, "PIN not accepted",
		"The institution did not accept the PIN (USSD-020).",
		"Enter the PIN again; the institution can reset a forgotten one.", false,
	},
	{
		PINLockedOut, "PIN_LOCKED_OUT", SeverityError, "Locked after wrong PINs",
		"Too many wrong PINs were entered for this number and app (USSD-023).",
		"Wait until the lock ends, or contact the institution.", false,
	},
	{
		SIMRecentlySwapped, "SIM_RECENTLY_SWAPPED", SeverityError, "SIM changed recently",
		"The operator reports a SIM swap within the block window, so the sensitive action was refused (USSD-024).",
		"Wait until the block window has passed, or approve the action in the registered app.", false,
	},
	{
		SIMSwapUnknown, "SIM_SWAP_UNKNOWN", SeverityError, "SIM-swap status unknown",
		"The operator gave no SIM-swap answer, and the security configuration refuses sensitive actions without one (USSD-024).",
		"Check the adapter's SIM-swap query, or change ussdSimSwapUnknown.", false,
	},
	{
		ChannelNotAllowed, "CHANNEL_NOT_ALLOWED", SeverityError, "Channel not allowed by the security profile",
		"The app's security profile or a guard refuses the text channel, and no approved exception covers it (USSD-026).",
		"Request a USSD exception for the app or the guard, or use the app.", false,
	},
	{
		ExceptionFactorsMissing, "EXCEPTION_FACTORS_MISSING", SeverityError, "Factors of the exception not verified",
		"An exception covers the action, and the session has not verified the factors it names (USSD-026).",
		"Verify the PIN, or approve the action in the registered app, as the exception requires.", false,
	},
	{
		SessionTokenInvalid, "SESSION_TOKEN_INVALID", SeverityError, "Session-bound token invalid",
		"The end-user token has expired, belongs to another session or runtime, or its proof was missing, wrong or used before (USSD-022).",
		"Start a new session and verify the PIN again.", false,
	},
	{
		USSDApprovalInvalid, "USSD_APPROVAL_INVALID", SeverityError, "USSD approval invalid",
		"The institution's approval is not signed by its registered key, has expired, or does not match the amount and payee that were shown (USSD-027).",
		"Repeat the transaction; check the institution's key if it happens again.", false,
	},
	{
		PushNotAllowed, "PUSH_NOT_ALLOWED", SeverityError, "USSD push not allowed",
		"This use of push is switched off, or consent, quiet hours, the daily limit or the PIN window do not allow it (USSD-029).",
		"Switch the use on with approval, ask for consent, or send it at another time.", false,
	},
	{
		ServerRuntimeRefused, "SERVER_RUNTIME_REFUSED", SeverityError, "Server runtime not enrolled",
		"The server runtime is unknown, revoked, or not enrolled for this app, or its certificate or proof does not match (USSD-031).",
		"Enrol the runtime for the app, or rotate its certificate and keys.", false,
	},
	{
		RiskLimitExceeded, "RISK_LIMIT_EXCEEDED", SeverityError, "Risk limit exceeded",
		"The action exceeds the amount or the number per day the app allows on USSD (USSD-025).",
		"Use the app for this action, or change the app's USSD risk limits.", false,
	},
	{
		AuthDelegateFailed, "AUTH_DELEGATE_FAILED", SeverityError, "Auth delegate failed",
		"The institution's auth delegate did not answer in time, or its reply does not follow the contract (USSD-020).",
		"Check the delegate's address, certificate and logs, and run its test from the app's channel settings.", false,
	},
	{
		DataResidencyMismatch, "DATA_RESIDENCY_MISMATCH", SeverityWarning, "Endpoint outside the data-residency region",
		"An adapter or delegate endpoint is declared in another region than the installation's data-residency region (USSD-037).",
		"Use an endpoint inside the region, or record why the data may leave it.", false,
	},
	{
		SMSNotAllowed, "SMS_NOT_ALLOWED", SeverityError, "SMS not allowed",
		"The app lacks the capability, the template is switched off, or consent or a daily limit does not allow the message (CHN-027).",
		"Approve the capability, switch the template on, or send the message later.", false,
	},
	{
		FunctionTimeout, "FUNCTION_TIMEOUT", SeverityError, "Function timed out",
		"The invocation ran longer than the wall-time limit of the function (FN-011, FN-053).",
		"Make the function do less work per call, or raise `function.timeout` or `function.deviceTimeout` within the registry maximum.", false,
	},
	{
		FunctionMemoryExceeded, "FUNCTION_MEMORY_EXCEEDED", SeverityError, "Function memory exceeded",
		"The module tried to grow its linear memory beyond the memory limit of the function (FN-011, FN-053).",
		"Reduce the memory the function needs, or raise `function.memory` or `function.deviceMemory` within the registry maximum.", false,
	},
	{
		FunctionCapabilityDenied, "FUNCTION_CAPABILITY_DENIED", SeverityError, "Function capability denied",
		"The function called a host capability it did not declare in its document or that the caller's grant does not cover; capabilities are deny-by-default (FN-012).",
		"Declare the capability in `function.json` and grant it to the calling plugin, or remove the call.", false,
	},
	{
		FunctionOutputTooLarge, "FUNCTION_OUTPUT_TOO_LARGE", SeverityError, "Function output too large",
		"The function returned more bytes than the output limit allows (FN-011).",
		"Return less data, page the result, or raise `function.outputSize` within the registry maximum.", false,
	},
	{
		FunctionCallDepthExceeded, "FUNCTION_CALL_DEPTH_EXCEEDED", SeverityError, "Function call depth exceeded",
		"Functions called other functions more deeply than the call-depth limit allows (FN-011).",
		"Flatten the call chain or merge functions; the depth limit cannot be raised above its maximum.", false,
	},
	{
		FunctionHTTPCallsExceeded, "FUNCTION_HTTP_CALLS_EXCEEDED", SeverityError, "Function HTTP calls exceeded",
		"One invocation made more outbound HTTP calls than the limit allows (FN-011).",
		"Reduce or batch the outbound calls, or raise `function.httpCalls` within the registry maximum.", false,
	},
	{
		FunctionTrapped, "FUNCTION_TRAPPED", SeverityError, "Function trapped",
		"The module trapped, for example on a panic, an unreachable instruction or an out-of-bounds access, and the host discarded the instance (FN-010, FN-022).",
		"Reproduce the failure with `plux fn test` and fix the fault in the function.", false,
	},
	{
		FunctionInputInvalid, "FUNCTION_INPUT_INVALID", SeverityError, "Function input invalid",
		"The input does not conform to the input schema derived from the function's types (FN-004, FN-022).",
		"Send input that matches the published input schema.", false,
	},
	{
		FunctionOutputInvalid, "FUNCTION_OUTPUT_INVALID", SeverityError, "Function output invalid",
		"The function returned output that does not conform to its output schema, or that is not valid UTF-8 JSON (FN-004, FN-015).",
		"Fix the function so that it returns a value of its declared output type.", false,
	},
	{
		FunctionEgressRefused, "FUNCTION_EGRESS_REFUSED", SeverityError, "Function egress refused",
		"The egress proxy refused an outbound call because the destination is outside the function's domain allowlist or resolves to a private address (FN-012, FN-017).",
		"Add the domain to the function's `capabilities.http` list, or call a public destination.", false,
	},
	{
		IdempotencyKeyConflict, "IDEMPOTENCY_KEY_CONFLICT", SeverityError, "Idempotency key reused with different input",
		"The idempotency key was already used for this function with a different input, so the server will not replay the stored result (FN-021).",
		"Use a new idempotency key for a new request, or resend the original input.", false,
	},
	{
		FunctionNotFound, "FUNCTION_NOT_FOUND", SeverityError, "Function not found",
		"No function with this name and version exists in the app and environment, or no active release of the app pins the requested version (FN-006, FN-020).",
		"Check the name and version, deploy the function, or publish a release that pins it.", false,
	},
	{
		FunctionAliasNotFound, "FUNCTION_ALIAS_NOT_FOUND", SeverityError, "Function alias not found",
		"The alias does not exist for this function in the app and environment (FN-006).",
		"Create the alias with `SetAlias`, or use an existing alias or version.", false,
	},
	{
		DeviceFunctionsDisabled, "DEVICE_FUNCTIONS_DISABLED", SeverityError, "Device functions disabled",
		"The security profile has `deviceFunctions` set to false, so the device does not run device-placed functions (FN-055).",
		"Enable `deviceFunctions` for the app, or place the function on the server.", false,
	},
	{
		FunctionRateLimited, "FUNCTION_RATE_LIMITED", SeverityError, "Function rate limited",
		"The invocation rate of the function, the app or the device exceeded its quota (FN-024).",
		"Retry after the interval in the response, or raise the quota within the registry maximum.", false,
	},
	{
		FunctionKVLimitExceeded, "FUNCTION_KV_LIMIT_EXCEEDED", SeverityError, "Function key-value limit exceeded",
		"A write would exceed the key count, total size or value size limit of the function's key-value store (FN-018).",
		"Delete entries, store smaller values, or raise `function.kvBytes`, `function.kvKeys` or `function.kvValueBytes` within the registry maximum.", false,
	},
	{
		FunctionABIUnsupported, "FUNCTION_ABI_UNSUPPORTED", SeverityError, "Function ABI unsupported",
		"The module reports an ABI version the host does not support, or imports a host function the host does not provide (FN-015).",
		"Rebuild the function with an SDK that targets a supported ABI version.", false,
	},
	{
		FunctionModuleInvalid, "FUNCTION_MODULE_INVALID", SeverityError, "Function module invalid",
		"The module is not valid WebAssembly, lacks a required export, or imports a server-only host function on a device (FN-015, FN-052).",
		"Rebuild the module with the Plux builder, and keep device functions free of server-only capabilities.", false,
	},
	{
		FunctionArtifactSignatureInvalid, "FUNCTION_ARTIFACT_SIGNATURE_INVALID", SeverityError, "Function artifact signature invalid",
		"The signature over the function artifact statement does not verify against the function-artifact key, so the host refuses to compile the module (FN-009).",
		"Deploy a module built by the Plux builder; never upload a module built elsewhere.", false,
	},
	{
		FunctionTestsFailed, "FUNCTION_TESTS_FAILED", SeverityError, "Function tests failed",
		"A stored test case of the function failed, which blocks deployment to production (FN-031).",
		"Run `plux fn test`, fix the function or the expectation, and build again.", false,
	},
	{
		FunctionCancelled, "FUNCTION_CANCELLED", SeverityError, "Function cancelled",
		"The caller cancelled the invocation or disconnected before it finished (FN-053).",
		"No action is needed; repeat the call if the result is still wanted.", false,
	},
	{
		FunctionInputTooLarge, "FUNCTION_INPUT_TOO_LARGE", SeverityError, "Function input too large",
		"The input is larger than the input-size limit allows (FN-011).",
		"Send less data, or raise `function.inputSize` within the registry maximum.", false,
	},
	{
		DeviceFunctionServerCapability, "DEVICE_FUNCTION_SERVER_CAPABILITY", SeverityError, "Device function requests a server capability",
		"A function placed on the device declares `http`, `secrets`, `claims` or another server-only capability (FN-008, FN-052).",
		"Place the function on the server, or remove the capability from its document.", false,
	},
	{
		FunctionReferenceUnresolved, "FUNCTION_REFERENCE_UNRESOLVED", SeverityError, "Function reference unresolved",
		"An action or grant names a function that no function document in the project defines (FN-006).",
		"Correct the function name or add its `functions/<name>/function.json`.", false,
	},
	{
		FunctionTypeMismatch, "FUNCTION_TYPE_MISMATCH", SeverityError, "Function type mismatch",
		"The values an `invokeFunction` action passes or reads do not match the function's input or output schema (ACT-001, FN-004).",
		"Change the action's bindings to match the schemas, or change the function's types.", false,
	},
	{
		FunctionBusinessError, "FUNCTION_BUSINESS_ERROR", SeverityError, "Function business error",
		"The function returned a business error declared in its own code, which carries a code, a message key and parameters for the action graph (FN-022).",
		"Handle the error in the action graph's error path; the code and message key come from the function.", false,
	},
	{
		CronExpressionInvalid, "CRON_EXPRESSION_INVALID", SeverityError, "Cron expression invalid",
		"The cron expression of a trigger cannot be parsed or schedules more often than allowed.",
		"Correct the expression.", false,
	},
	{
		WebhookSignatureInvalid, "WEBHOOK_SIGNATURE_INVALID", SeverityError, "Inbound webhook signature invalid",
		"The signature of an inbound webhook request does not verify.",
		"Check the shared secret and the signing scheme of the sender.", false,
	},
	{
		WebhookReplayed, "WEBHOOK_REPLAYED", SeverityError, "Inbound webhook replayed",
		"An inbound webhook request was already processed or is outside the replay window.",
		"Send a new request with a fresh timestamp and identifier.", false,
	},
	{
		FunctionBuildFailed, "FUNCTION_BUILD_FAILED", SeverityError, "Function build failed",
		"The build did not produce a module; the diagnostics name the compiler or linker error (FN-016).",
		"Fix the reported errors and build again.", false,
	},
	{
		FunctionDependencyNotVendored, "FUNCTION_DEPENDENCY_NOT_VENDORED", SeverityError, "Function dependency not vendored",
		"A dependency the lock file names was not sent as its published crate archive, an archive does not match its checksum or is malformed, or the source holds a `vendor/` directory; builds are offline and locked (FN-003, FN-016, ADR-0105).",
		"Deploy with `plux fn deploy`, which runs `cargo fetch` and sends the published archive of every crates.io dependency; remove any `vendor/` directory from the source.", false,
	},
	{
		FunctionBuildScriptRefused, "FUNCTION_BUILD_SCRIPT_REFUSED", SeverityError, "Function build script refused",
		"A dependency uses a build script or procedural macro that is not on the builder's allowlist, does not come from crates.io, or is not the published archive the allowlist pins (FN-016, ADR-0105).",
		"Remove the dependency, or ask the operator to review and allowlist it.", false,
	},
	{
		FunctionBuildLimitExceeded, "FUNCTION_BUILD_LIMIT_EXCEEDED", SeverityError, "Function build limit exceeded",
		"The build exceeded its time or memory limit, or the module or archive exceeded its size limit (FN-010, FN-016).",
		"Reduce the crate or its dependencies, or raise `function.buildTimeout`, `function.buildMemory`, `function.moduleSize` or `function.sourceArchiveSize` within the registry maximum.", false,
	},
	{
		FunctionSchemaDerivationFailed, "FUNCTION_SCHEMA_DERIVATION_FAILED", SeverityError, "Function schema derivation failed",
		"The builder could not read the input and output schemas from the module (FN-004).",
		"Make the handler's input and output types derive their schemas, then build again.", false,
	},
	{
		FunctionDeclarationMismatch, "FUNCTION_DECLARATION_MISMATCH", SeverityError, "Function declaration mismatch",
		"The placement or name that the crate asserts differs from the function document (FN-008, FN-016), or the function's output does not have the shape of the type its document names as `outputType` (FN-004).",
		"Make the crate and `function.json` agree on the name and placement, and the output type on the fields of the type `outputType` names.", false,
	},
	{
		FunctionBuildNotReproducible, "FUNCTION_BUILD_NOT_REPRODUCIBLE", SeverityError, "Function build not reproducible",
		"Two builds of the same source, lock file and toolchain produced different modules (FN-019).",
		"Remove the source of nondeterminism, such as embedded paths, times or random values, and build again.", false,
	},

	// Governance.
	{
		ApprovalRequired, "APPROVAL_REQUIRED", SeverityError, "Approval required",
		"The change needs an approval under the organisation policy and has none yet.",
		"Request an approval and repeat the call once it is granted.", false,
	},
	{
		ApprovalInvalidated, "APPROVAL_INVALIDATED", SeverityError, "Approval invalidated by a content change",
		"The content changed after it was approved, so the approval no longer applies.",
		"Request a new approval for the changed content.", false,
	},
	{
		ApproverNotEligible, "APPROVER_NOT_ELIGIBLE", SeverityError, "Approver not eligible",
		"The approver is the author or does not belong to the team or hold the role the policy requires.",
		"Ask an eligible approver.", false,
	},
	{
		ApprovalExpired, "APPROVAL_EXPIRED", SeverityError, "Approval expired",
		"The approval is older than the policy allows.",
		"Request a new approval.", false,
	},
	{
		BreakGlassJustificationRequired, "BREAK_GLASS_JUSTIFICATION_REQUIRED", SeverityError, "Break-glass justification required",
		"A break-glass action needs a written justification and none was given.",
		"Add a justification and repeat the call.", false,
	},
	{
		PostHocReviewOverdue, "POST_HOC_REVIEW_OVERDUE", SeverityWarning, "Post-hoc review overdue",
		"A break-glass action was not reviewed within the period the policy sets.",
		"Complete the review of the break-glass action.", false,
	},
	{
		ChangeFreezeActive, "CHANGE_FREEZE_ACTIVE", SeverityError, "Change freeze active",
		"A change freeze blocks this action in this scope.",
		"Wait for the freeze to end, or invoke break-glass if you may.", false,
	},
	{
		MultiFactorRequired, "MULTI_FACTOR_REQUIRED", SeverityError, "Second factor required",
		"The capability this call needs — publishing, approving, managing keys or managing members — requires a second factor, and the session has not completed one (SEC-100).",
		"Complete the second factor and repeat the call.", false,
	},
	{
		AuthenticationRequired, "AUTHENTICATION_REQUIRED", SeverityError, "Authentication required",
		"The call carried no credential, or one that has expired or been revoked.",
		"Sign in again, or use a valid access token.", false,
	},
	{
		EditingLockHeld, "EDITING_LOCK_HELD", SeverityError, "Editing lock held by another user",
		"Editing a plugin requires holding its lock, and someone else holds it. The lock expires two minutes after the holder's last heartbeat (SRV-040).",
		"Ask the holder for the lock, wait for it to expire, or take it over if you may (SRV-041).", false,
	},
	{
		PermissionDenied, "PERMISSION_DENIED", SeverityError, "Permission denied",
		"The caller does not hold the permission this call needs on this resource. Authorisation is deny-by-default (SEC-102).",
		"Ask an administrator of the organisation for the permission the message names.", false,
	},
	{
		ResourceNotFound, "RESOURCE_NOT_FOUND", SeverityError, "Not found",
		"The resource does not exist, or the caller may not see it. The two are reported the same way, so that the API does not disclose what exists in another organisation.",
		"Check the identifier, and that you have access to the organisation that owns it.", false,
	},
	{
		ResourceExists, "RESOURCE_EXISTS", SeverityError, "Already exists",
		"Something with this key already exists where keys must be unique, such as an organisation, team, app, environment or channel key.",
		"Choose another key, or use the existing resource.", false,
	},
	{
		PreconditionFailed, "PRECONDITION_FAILED", SeverityError, "Precondition failed",
		"The call is valid but the resource is not in a state that allows it, such as removing an organisation's last owner or accepting an invitation that has expired.",
		"Read the message for the state that blocks the call, change it, and repeat the call.", false,
	},
	{
		RateLimited, "RATE_LIMITED", SeverityError, "Rate limit exceeded",
		"The caller has made more requests than the limit for this principal, device or address allows (SRV-065).",
		"Retry after the interval the response reports.", false,
	},
	{
		ReleaseInconsistent, "RELEASE_INCONSISTENT", SeverityError, "Versions compiled against different sources",
		"A plugin version in the release was compiled against app-level documents or assets other than the release's, so its bundle would differ if it were compiled with them (REL-003).",
		"Publish the plugin again against the current app version, then create the release.", false,
	},
	{
		WarningsNotAcknowledged, "WARNINGS_NOT_ACKNOWLEDGED", SeverityError, "Warnings not acknowledged",
		"The publish found warnings, and the publisher did not acknowledge them (SRV-051).",
		"Fix the warnings, or publish again acknowledging them.", false,
	},
	{
		PluginNotPublished, "PLUGIN_NOT_PUBLISHED", SeverityError, "Plugin has no published version",
		"An app release holds exactly one version of every active plugin and one app bundle, and this one has none (REL-002).",
		"Publish the plugin, or delete it, before creating the release.", false,
	},
	{
		AssetsNotReady, "ASSETS_NOT_READY", SeverityError, "Assets still being processed",
		"A publish waits until every image asset of the app has its variants (CMP-030), since a bundle compiled without them would differ from the release's (REL-003). Some were still being processed when the wait, publish.assetWait, ran out: the worker's asset jobs are slow, failing or not running.",
		"Check the assets' processing state, and the worker's asset jobs if an asset stays pending; publish again once every asset is ready.", false,
	},
	{
		HostBuildIncompatible, "HOST_BUILD_INCOMPATIBLE", SeverityWarning, "Host build lacks a native entry",
		"The release uses a native route, native slot or custom action that the native catalogue of one of the app's host builds lacks, or declares with other parameters, props, events, inputs or result types. Devices of that build keep receiving the newest release compatible with it (WGT-032, REL-080).",
		"Ship a host build that registers the entry and upload its catalogue with plux native sync, or keep the release from using the entry; the publisher acknowledges the warning to publish anyway.", false,
	},
	{
		ReleaseRequestState, "RELEASE_REQUEST_STATE", SeverityError, "Release request is at another step",
		"The call completes a step the release request is not at, or the step's exit condition does not hold yet: the request has not reached it, was moved back by a changed draft, or is held (STU-100, F11).",
		"Read the request again to see its step and hold, and repeat the call for that step.", false,
	},
	{
		ReleaseRequestEnded, "RELEASE_REQUEST_ENDED", SeverityError, "Release request has ended",
		"The release request was released, rejected, expired or cancelled, and an ended request takes no further step (STU-100).",
		"Open a new release request for the app and channel.", false,
	},
	{
		VisualDiffRequired, "VISUAL_DIFF_REQUIRED", SeverityError, "Visual diff not finished",
		"Approvers need a finished visual diff of the exact content before the request can ask for approval (GOV-023, STU-100). The diff is missing, still queued or running, failed, or was rendered for other content. While the visual diff is parked (ADR-0113) the server does not return this error.",
		"Request the visual diff and wait for it to finish; request it again if it failed or the content changed.", false,
	},
	{
		LibraryPublicScanFailed, "LIBRARY_PUBLIC_SCAN_FAILED", SeverityError, "Public scan found sensitive content",
		"A template or component cannot be made public while its content holds a secret, a field tagged sensitive, or a URL that is not reachable from the public internet (STU-081, ADR-0098). The error names each finding by its JSON pointer and category, never by its value.",
		"Remove or replace the content at each pointer, save a new version and make that version public.", false,
	},
	{
		InternalServerError, "INTERNAL_SERVER_ERROR", SeverityError, "Internal error",
		"The server failed in a way it does not recognise. The incident identifier in the message appears in the server's logs; nothing else about the failure is returned.",
		"Retry the call. If it keeps failing, give the incident identifier to the operator of the installation.", false,
	},
	{
		UpstreamUnavailable, "UPSTREAM_UNAVAILABLE", SeverityError, "A service the server depends on is unavailable",
		"The server could not reach a service outside it that the call needs, such as the single sign-on provider.",
		"Retry later. If it persists, the operator checks the service and the server's outbound network.", false,
	},
	{
		TranslationStateForbidden, "TRANSLATION_STATE_FORBIDDEN", SeverityError, "Translation state not allowed",
		"The save sets a message to approved, or changes the text of a message that stays approved, and the caller does not hold translations.approve (I18N-008).",
		"Ask a member who holds translations.approve to approve the message, or save it at another state; a changed text of a message without that permission is saved as translated.", false,
	},
	{
		TranslationDocumentForbidden, "TRANSLATION_DOCUMENT_FORBIDDEN", SeverityError, "Document not editable with translations.edit",
		"A caller who holds translations.edit but not app.manage may save only the messages and states of an existing translations document (translations/<locale>.json); the save touches another document, another property, or creates the document (I18N-008).",
		"Save only messages and states of an existing translations document, or ask for app.manage.", false,
	},

	// Studio, CLI and AI.
	{
		RoleUnknown, "ROLE_UNKNOWN", SeverityError, "Role unknown",
		"The role does not exist in the organisation.",
		"Use an existing role.", false,
	},
	{
		PermissionNotInCatalogue, "PERMISSION_NOT_IN_CATALOGUE", SeverityError, "Permission not in the catalogue",
		"The permission is not in the permission catalogue.",
		"Use a permission from the catalogue.", false,
	},
	{
		ScopeInvalid, "SCOPE_INVALID", SeverityError, "Scope invalid",
		"The scope of a grant does not name an environment or app of the organisation.",
		"Use a scope that names an environment or app of the organisation.", false,
	},
	{
		LastOwnerCannotBeRemoved, "LAST_OWNER_CANNOT_BE_REMOVED", SeverityError, "Last owner cannot be removed",
		"The change would leave the organisation without an owner.",
		"Make another member an owner first.", false,
	},
	{
		RestrictionPatternInvalid, "RESTRICTION_PATTERN_INVALID", SeverityError, "Restriction pattern invalid",
		"A restriction names a permission or wildcard that matches nothing in the permission catalogue, names none, or sets an environment without an app (GOV-006).",
		"Name catalogue permissions, or the wildcards *, <area>.* or <area>.<feature>.*, and give an app when you name an environment.", false,
	},
	{
		RestrictionLocksOutOwner, "RESTRICTION_LOCKS_OUT_OWNER", SeverityError, "Restriction would lock out the last owner",
		"The change would leave no owner able to manage members, roles and restrictions (GOV-006).",
		"Keep at least one owner who can manage members, roles and restrictions, or restrict someone else.", false,
	},
	{
		RestrictionExceedsCaller, "RESTRICTION_EXCEEDS_CALLER", SeverityError, "Restriction exceeds the caller's own rights",
		"The caller restricts a permission it does not hold in the scope named, or restricts itself in a scope wider than its own grants (GOV-006).",
		"Restrict only permissions you hold, in a scope you hold them in; ask an owner for anything wider.", false,
	},
	{
		RestrictionLimitReached, "RESTRICTION_LIMIT_REACHED", SeverityError, "Restriction limit reached",
		"The organisation or the subject already has the most restrictions, or the restriction names more patterns than the limits registry allows (LIM-001).",
		"Delete a restriction that is no longer needed, merge patterns, or ask an operator to raise the limit.", false,
	},
	{
		ExperimentOverlapsLayer, "EXPERIMENT_OVERLAPS_LAYER", SeverityError, "Experiment overlaps its layer",
		"Another running experiment in the same layer targets the same audience.",
		"End the other experiment or choose another layer.", false,
	},
	{
		SampleSizeNotReached, "SAMPLE_SIZE_NOT_REACHED", SeverityError, "Sample size not reached",
		"The experiment has not collected the sample size needed to declare a winner.",
		"Wait for the required sample size.", false,
	},
	{
		SampleRatioMismatch, "SAMPLE_RATIO_MISMATCH", SeverityError, "Sample ratio mismatch",
		"The observed split of the experiment differs from the configured weights beyond chance.",
		"Investigate the assignment before trusting the results.", false,
	},
	{
		FlagTypeChangeRefused, "FLAG_TYPE_CHANGE_REFUSED", SeverityError, "Flag type change refused",
		"The type of an existing flag cannot be changed.",
		"Create a new flag with the new type.", false,
	},
	{
		IngestionOverQuota, "INGESTION_OVER_QUOTA", SeverityError, "Ingestion over quota",
		"The telemetry ingested exceeds the quota of the organisation.",
		"Reduce the event volume or ask for a higher quota.", false,
	},
	{
		RetentionChangeScheduled, "RETENTION_CHANGE_SCHEDULED", SeverityInfo, "Retention change scheduled",
		"A change of the retention period is scheduled and takes effect later.",
		"No action is needed; cancel the change if it is not intended.", false,
	},
	{
		ExportDestinationUnreachable, "EXPORT_DESTINATION_UNREACHABLE", SeverityError, "Export destination unreachable",
		"The server could not reach the export destination.",
		"Check the destination address and credentials.", false,
	},
	{
		ChannelMisconfigured, "CHANNEL_MISCONFIGURED", SeverityError, "Notification channel misconfigured",
		"The settings of the notification channel are incomplete or invalid.",
		"Correct the channel settings.", false,
	},
	{
		DeliveryFailed, "DELIVERY_FAILED", SeverityError, "Delivery failed after retries",
		"A notification or webhook could not be delivered after all retries.",
		"Check the destination and send the notification again.", false,
	},
	{
		SIEMDestinationUnreachable, "SIEM_DESTINATION_UNREACHABLE", SeverityError, "SIEM destination unreachable",
		"The server could not reach the SIEM destination for the audit export.",
		"Check the destination address and credentials.", false,
	},
	{
		SubjectNotFound, "SUBJECT_NOT_FOUND", SeverityError, "Subject not found",
		"No data subject matches the request.",
		"Check the subject identifier.", false,
	},
	{
		ReconstructionDataExpired, "RECONSTRUCTION_DATA_EXPIRED", SeverityError, "Reconstruction data no longer retained",
		"The data needed to reconstruct the state is past its retention period.",
		"Choose a point in time within the retention period.", false,
	},
	{
		GitRemoteRefused, "GIT_REMOTE_REFUSED", SeverityError, "Git remote refused",
		"The Git remote rejected the export.",
		"Check the remote address, credentials and branch protection.", false,
	},
	{
		EnterpriseFeatureNotLicensed, "ENTERPRISE_FEATURE_NOT_LICENSED", SeverityError, "Enterprise feature not licensed",
		"The feature belongs to the enterprise edition and the licence does not include it.",
		"Install a licence that includes the feature.", false,
	},
	{
		LicenseInvalid, "LICENSE_INVALID", SeverityError, "Licence invalid",
		"The licence does not verify or does not belong to this installation.",
		"Install a valid licence.", false,
	},
	{
		LicenseExpired, "LICENSE_EXPIRED", SeverityWarning, "Licence expired",
		"The licence is past its expiry and the grace period is running.",
		"Install a renewed licence before the grace period ends.", false,
	},
	{
		LicenseLimitExceeded, "LICENSE_LIMIT_EXCEEDED", SeverityError, "Licence limit exceeded",
		"The change would exceed a limit of the licence, such as the number of seats.",
		"Reduce usage or install a licence with a higher limit.", false,
	},
	{
		AIOutputInvalid, "AI_OUTPUT_INVALID", SeverityError, "AI output invalid",
		"The model's answer still had errors after the repair attempts, so nothing was proposed (AI-003).",
		"Say the request in smaller steps, or choose a stronger model for the task.", false,
	},
	{
		AIProviderUnreachable, "AI_PROVIDER_UNREACHABLE", SeverityError, "AI provider not reachable",
		"The model's provider did not answer, failed, or broke off the answer (AI-001).",
		"Try again in a moment. If it stays, check the provider's address and status in Admin.", false,
	},
	{
		AICredentialRefused, "AI_CREDENTIAL_REFUSED", SeverityError, "AI provider refused the credential",
		"The provider does not accept the credential stored for it (AI-001).",
		"Enter a valid credential for the provider in Admin and test the model again.", false,
	},
	{
		AIProviderRateLimited, "AI_PROVIDER_RATE_LIMITED", SeverityError, "AI provider is limiting requests",
		"The provider takes no more requests for now, or its own quota is used up (AI-001).",
		"Wait and try again, or raise the quota with the provider.", false,
	},
	{
		AIModelNotConfigured, "AI_MODEL_NOT_CONFIGURED", SeverityError, "No AI model for this task",
		"No provider and model is set up for the task; AI is off until one is (AI-001).",
		"Add a provider and a model in Admin and assign it to the task.", false,
	},
	{
		AINotAllowed, "AI_NOT_ALLOWED", SeverityError, "AI is not allowed here",
		"The installation or the organisation has switched AI off, or allows local providers only and the model is not one (AI-040).",
		"Ask an administrator to allow AI or to set up a local model.", false,
	},
	{
		AIQuotaExceeded, "AI_QUOTA_EXCEEDED", SeverityError, "AI quota used up",
		"The person or the organisation has used the AI requests or tokens its limits allow for now (AI-041).",
		"Wait until the period ends, or ask an administrator to raise the limit.", false,
	},
	{
		AISecretInText, "AI_SECRET_IN_TEXT", SeverityError, "Text looks like a credential",
		"The prompt or the project holds a text that looks like a key or a password, so nothing was sent to the model (AI-040).",
		"Remove the credential, store it as a secret, and replace it if it was ever shared.", false,
	},
	{
		AIContextTooLarge, "AI_CONTEXT_TOO_LARGE", SeverityError, "Request too large for the model",
		"The request does not fit the model's context window or the conversation limit (AI-004).",
		"Select a smaller part of the page, shorten the prompt, or choose a model with a larger context window.", false,
	},
	{
		AIModelAbilityMissing, "AI_MODEL_ABILITY_MISSING", SeverityError, "Model lacks an ability",
		"The task needs something the model was tested not to have, such as reading images (AI-011).",
		"Choose a model with the ability for the task.", false,
	},
	{
		AIProposalClosed, "AI_PROPOSAL_CLOSED", SeverityError, "Proposal expired or decided",
		"The proposal has been accepted, rejected or replaced already, or it is older than proposals are kept (AI-005, AI-043).",
		"Send the request again.", false,
	},
	{
		AIChangeConflict, "AI_CHANGE_CONFLICT", SeverityError, "Change conflicts with a newer edit",
		"What the change was made for has been edited, moved or removed since, so the change was left out (AI-005).",
		"Look at the current draft, and send the request again if the change is still wanted.", false,
	},
	{
		AIOperationNotAllowed, "AI_OPERATION_NOT_ALLOWED", SeverityError, "Not allowed for AI",
		"The model insisted on a change that only a person may make, such as one to the app's security settings (AI-042).",
		"Make this change yourself, and ask the model for the rest.", false,
	},
	{
		AIProviderAnswerInvalid, "AI_PROVIDER_ANSWER_INVALID", SeverityError, "Unexpected answer from the AI provider",
		"The provider refused the request or answered in a form that is not the chat completions API (AI-001).",
		"Check the provider's address and the model's name in Admin and test the model again.", false,
	},
	{
		CLIConfigurationInvalid, "CLI_CONFIGURATION_INVALID", SeverityError, "Invalid CLI configuration",
		"A command-line argument, flag or configuration value is invalid.",
		"Run the command with `--help` to see the accepted arguments.", false,
	},
	{
		ProjectNotFound, "PROJECT_NOT_FOUND", SeverityError, "Project not found",
		"The directory does not contain a Plux project: `app.json` is missing (SCH-006).",
		"Run the command in a project directory, or pass the project's path.", false,
	},
	{
		FileSystemError, "FILE_SYSTEM_ERROR", SeverityError, "File system error",
		"A file or directory could not be read or written.",
		"Check that the path exists and is accessible.", false,
	},
	{
		DevSessionExpired, "DEV_SESSION_EXPIRED", SeverityError, "Dev session expired",
		"The dev session reached its lifetime or sat idle for longer than its limits allow, or it was ended, so the server closed its device channel (DEV-002).",
		"Start a new dev session and pair the device again.", false,
	},
	{
		PairingTokenExpired, "PAIRING_TOKEN_EXPIRED", SeverityError, "Pairing token expired",
		"The pairing token was presented after its short lifetime ended (DEV-002).",
		"Show a fresh pairing code or QR and pair again.", false,
	},
	{
		PairingTokenUsed, "PAIRING_TOKEN_ALREADY_USED", SeverityError, "Pairing token already used",
		"The pairing token has been consumed by an earlier pairing; a token works once (DEV-002).",
		"Show a fresh pairing code or QR and pair again.", false,
	},
	{
		DevSessionEnvironment, "DEV_SESSION_ENVIRONMENT_NOT_ALLOWED", SeverityError, "Environment not allowed for dev sessions",
		"Dev sessions are only available for environments whose kind is not production (DEV-003).",
		"Create the dev session in a development or staging environment.", false,
	},
	{
		DeviceNotPaired, "DEVICE_NOT_PAIRED", SeverityError, "Device not paired",
		"The device is not paired with this dev session, or its pairing was revoked or ended with the session (DEV-002).",
		"Pair the device with the session again.", false,
	},
	{
		SocketTicketInvalid, "SOCKET_TICKET_INVALID", SeverityError, "Socket ticket invalid",
		"The ticket presented at the WebSocket upgrade is unknown, expired, already used, or bound to another device key (DEV-002).",
		"Pair again to obtain a fresh socket ticket.", false,
	},
	{
		DevCommandNotAllowed, "DEV_COMMAND_NOT_ALLOWED", SeverityError, "Command not allowed",
		"The caller may not send this command to the device, or the command is not allowed for the session's environment or the device's build (DEV-011, DEV-031).",
		"Ask for the permission the command needs, or use a build that allows it.", false,
	},
	{
		DevPatchRejected, "DEV_PATCH_REJECTED", SeverityError, "Patch rejected",
		"The document patch did not validate or compile, so nothing was pushed to the devices; the diagnostics are in the error's details (DEV-010).",
		"Fix the diagnostics and push the patch again.", false,
	},
	{
		DevSessionDeviceLimit, "DEV_SESSION_DEVICE_LIMIT_REACHED", SeverityError, "Session device limit reached",
		"The dev session already has as many paired devices as the limit `devSession.devicesPerSession` allows (DEV-002).",
		"End the pairing of a device that is no longer needed, or start another session.", false,
	},
	{
		DevEventTooLarge, "DEV_EVENT_TOO_LARGE", SeverityError, "Event too large",
		"A device event exceeds the limit `devtools.eventBytes` and was dropped; the stream records the drop (DEV-021).",
		"Nothing to change: reduce what the event carries, such as the size of a state value.", false,
	},
	{
		NumberMismatch, "NUMBER_MISMATCH", SeverityError, "Number does not match",
		"The number picked on the phone is not the one Studio showed, so the phone's sign-in or its request to join the dev session was cancelled (DEV-002).",
		"Start again on the phone and pick the number Studio shows.", false,
	},
	{
		NoLiveStudioSession, "NO_LIVE_STUDIO_SESSION", SeverityError, "No live Studio session",
		"A phone joins the dev session Studio opens for an app, and this person has none open for the app (DEV-002).",
		"Open the app in Studio, then choose it on the phone again.", false,
	},
	{
		PhoneRequestClosed, "PHONE_REQUEST_CLOSED", SeverityError, "Phone request closed",
		"The phone's sign-in or join request expired, was already used, or was cancelled or denied in Studio (DEV-002).",
		"Start again on the phone.", false,
	},

	{
		DevBundleSignatureInvalid, "DEV_BUNDLE_SIGNATURE_INVALID", SeverityError, "Dev bundle signature invalid",
		"A bundle pushed to the device in a dev session does not verify against the development root the device pinned when it paired (DEV-003, SEC-052).",
		"Nothing to change on the device: the bundle was refused; pair again if the session's development key changed.", false,
	},
	{
		HotApplyRefused, "HOT_APPLY_REFUSED", SeverityWarning, "Hot apply reset state",
		"A pushed patch changed the state schema of a page, so the runtime reset the incompatible scopes instead of keeping them; compatible scopes were kept (DEV-010).",
		"Nothing to change: the stream names the scopes that were reset; reopen the screen to reach the state you want.", false,
	},
	{
		DevCommandUnsupported, "DEV_COMMAND_UNSUPPORTED", SeverityError, "Command unsupported by this runtime",
		"The device's runtime or build does not implement the command, such as an overlay or a security detection the platform cannot simulate (DEV-011, DEV-031).",
		"Update the host app to a runtime that supports the command.", false,
	},
	{
		TraceFileUnreadable, "TRACE_FILE_UNREADABLE", SeverityError, "Trace file unreadable",
		"The file is not a trace export: it is not compressed, its header is missing or has a newer format version, or an event is truncated (DEV-021).",
		"Export the trace again, or open it with a newer version of the tool.", false,
	},

	// Golden test harness.
	{
		GoldenHarnessFailed, "GOLDEN_HARNESS_FAILED", SeverityError, "Golden test harness failed",
		"The golden test harness could not render or compare a screen, so no result was recorded (TST-003).",
		"Read the harness output in the error's details, and rerun the golden tests.", false,
	},
	{
		FlutterSDKUnavailable, "FLUTTER_SDK_UNAVAILABLE", SeverityError, "Flutter SDK unavailable",
		"The Flutter SDK needed to run golden tests is not installed or not on the path, so the tests could not start (TST-003).",
		"Install the Flutter version pinned in the Makefile and make it available on the path.", false,
	},
	{
		SimulatorProfileInvalid, "SIMULATOR_PROFILE_INVALID", SeverityError, "Simulator profile invalid",
		"The operator profile for the USSD simulator does not match its schema (USSD-003).",
		"Correct the profile; schema/ussd/profiles has complete examples.", false,
	},
	{
		OwnershipProofFailed, "OWNERSHIP_PROOF_FAILED", SeverityError, "Ownership of the short code not proven",
		"The verification dial did not arrive, carried another number, or came too late (USSD-012).",
		"Start the proof again and dial the code shown within its time limit.", false,
	},
	{
		USSDScriptFailed, "USSD_SCRIPT_FAILED", SeverityError, "USSD script failed",
		"A screen of the scripted session differs from what the script expects (CLI-009).",
		"Compare the expected and the actual screen in the output.", false,
	},
}
