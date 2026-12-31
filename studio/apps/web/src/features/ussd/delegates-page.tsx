// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { Code, ConnectError } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { type TestUssdDelegateResponse, type UssdDelegate, UssdIdentityService } from "@plux/api";
import { AlertDialog, Button, Field, Input, Select, StatusPill, Textarea } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { Spinner } from "@plux/ui/components/spinner";
import { type FormEvent, type ReactElement, useState } from "react";
import { DataTable, PageEmpty } from "../../components/page.tsx";
import { Refusal } from "../../components/refusal.tsx";
import { useCan, useRpc } from "../admin/use-admin.ts";
import { Frame, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, useAppTarget } from "./route-fields.tsx";
import { ussdMessages } from "./ussd.messages.ts";

type Purpose = "auth" | "storage";

/**
 * The delegates of an app and environment: how each is called, its certificate and region, the institution's keys and
 * a test call that carries no real PIN. Secrets are written and never read back (STU-147, USSD-020, USSD-037).
 */
export function DelegatesPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const { apps, target, setChosen } = useAppTarget();
  const { run, error } = useChange();
  return (
    <Frame
      id="ussd-delegates"
      title={m.delegatesTitle}
      caption={m.delegatesCaption}
      loading={apps.isPending}
      error={apps.error}
      saveError={error}
    >
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <TargetFields apps={apps.data?.apps ?? []} value={target} onChange={setChosen} />
          </div>
          {(["auth", "storage"] as const).map((purpose) => (
            <Delegate
              key={`${purpose}:${target.appId}:${target.environment}`}
              purpose={purpose}
              target={target}
              run={run}
            />
          ))}
        </>
      )}
    </Frame>
  );
}

function Delegate({
  purpose,
  target,
  run,
}: {
  readonly purpose: Purpose;
  readonly target: Target;
  readonly run: Run;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const canManage = useCan("ussd.manage");
  const title = purpose === "auth" ? m.authDelegate : m.storageDelegate;
  // A delegate that was never configured is an empty form, not a failure.
  const read = useUssdQuery(["delegate", target.appId, target.environment, purpose], async () => {
    try {
      return (await rpc.getUssdDelegate({ ...target, purpose })).delegate ?? null;
    } catch (e) {
      if (ConnectError.from(e).code === Code.NotFound) {
        return null;
      }
      throw e;
    }
  });
  // A saved form starts afresh, so no key stays in the page.
  const [round, setRound] = useState(0);
  const delegate = read.data ?? undefined;
  return (
    <section className="flex flex-col gap-3" aria-label={title}>
      <h2 className="text-label font-medium">{title}</h2>
      {read.isPending ? (
        <Spinner />
      ) : read.error !== null ? (
        <Refusal error={read.error} />
      ) : (
        <>
          {delegate === undefined && <p className="text-caption text-muted-foreground">{m.notConfigured}</p>}
          {delegate?.outsideResidencyRegion === true && (
            <p role="note" className="text-caption text-muted-foreground">
              {m.residency}
            </p>
          )}
          <SettingsForm
            key={`${delegate?.version ?? 0n}:${round}`}
            purpose={purpose}
            target={target}
            delegate={delegate}
            canManage={canManage}
            run={run}
            onSaved={() => setRound((n) => n + 1)}
          />
          {purpose === "auth" && delegate !== undefined && (
            <>
              <Keys target={target} delegate={delegate} canManage={canManage} run={run} />
              <TestCall target={target} canManage={canManage} run={run} />
            </>
          )}
        </>
      )}
    </section>
  );
}

/** Only the fields of the chosen transport are sent: an endpoint has certificates, a function has none. */
function settingsFor(f: {
  readonly transport: string;
  readonly endpoint: string;
  readonly fn: string;
  readonly serverRoots: string;
  readonly certificate: string;
  readonly key: string;
  readonly allowPrivate: boolean;
}) {
  const https = f.transport === "https";
  return {
    transport: f.transport,
    endpoint: https ? f.endpoint.trim() : "",
    function: https ? "" : f.fn.trim(),
    serverRoots: https ? f.serverRoots : "",
    clientCertificate: https ? f.certificate : "",
    clientKey: https ? f.key : "",
    allowPrivateAddresses: https && f.allowPrivate,
  };
}

function SettingsForm({
  purpose,
  target,
  delegate,
  canManage,
  run,
  onSaved,
}: {
  readonly purpose: Purpose;
  readonly target: Target;
  readonly delegate: UssdDelegate | undefined;
  readonly canManage: boolean;
  readonly run: Run;
  readonly onSaved: () => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const [transport, setTransport] = useState(delegate?.transport || "https");
  const [endpoint, setEndpoint] = useState(delegate?.endpoint ?? "");
  const [fn, setFn] = useState(delegate?.function ?? "");
  const [serverRoots, setServerRoots] = useState(delegate?.serverRoots ?? "");
  const [certificate, setCertificate] = useState(delegate?.clientCertificate ?? "");
  const [key, setKey] = useState("");
  const [region, setRegion] = useState(delegate?.region ?? "");
  const [allowPrivate, setAllowPrivate] = useState(delegate?.allowPrivateAddresses ?? false);
  const [enabled, setEnabled] = useState(delegate?.enabled ?? false);
  const https = transport === "https";
  const id = `ussd-delegate-enabled-${purpose}`;
  const privateId = `ussd-delegate-private-${purpose}`;
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const done = await run(() =>
      rpc.putUssdDelegate({
        ...target,
        ...settingsFor({ transport, endpoint, fn, serverRoots, certificate, key, allowPrivate }),
        purpose,
        region: region.trim().toUpperCase(),
        enabled,
        expectedVersion: delegate?.version ?? 0n,
      }),
    );
    if (done) {
      onSaved();
    }
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.saveDelegate} onSubmit={submit}>
      <Field label={m.transport}>
        <Select
          label={m.transport}
          options={[
            { value: "https", label: m.transportHttps },
            { value: "function", label: m.transportFunction },
          ]}
          value={transport}
          onValueChange={setTransport}
        />
      </Field>
      {https ? (
        <>
          <Field label={m.endpoint}>
            <Input required={true} type="url" value={endpoint} onChange={(e) => setEndpoint(e.target.value)} />
          </Field>
          <Field label={m.serverRoots}>
            <Textarea value={serverRoots} onChange={(e) => setServerRoots(e.target.value)} />
          </Field>
          <Field label={m.clientCertificate}>
            <Textarea value={certificate} onChange={(e) => setCertificate(e.target.value)} />
          </Field>
          <Field label={m.clientKey} description={delegate?.clientKeySet === true ? m.clientKeyKept : m.clientKeyWrite}>
            <Textarea autoComplete="off" spellCheck={false} value={key} onChange={(e) => setKey(e.target.value)} />
          </Field>
          <div className="flex items-center gap-2 text-sm">
            <Checkbox id={privateId} checked={allowPrivate} onCheckedChange={(v) => setAllowPrivate(v === true)} />
            <label htmlFor={privateId}>{m.delegatePrivate}</label>
          </div>
          {allowPrivate && (
            <p role="alert" className="text-caption text-danger">
              {m.delegatePrivateWarning}
            </p>
          )}
        </>
      ) : (
        <Field label={m.functionName}>
          <Input required={true} value={fn} onChange={(e) => setFn(e.target.value)} />
        </Field>
      )}
      <Field label={m.delegateRegion}>
        <Input value={region} onChange={(e) => setRegion(e.target.value)} />
      </Field>
      <div className="flex items-center gap-2 text-sm">
        <Checkbox id={id} checked={enabled} onCheckedChange={(v) => setEnabled(v === true)} />
        <label htmlFor={id}>{m.enabled}</label>
      </div>
      <div className="flex gap-2">
        <Button type="submit" disabled={!canManage}>
          {m.saveDelegate}
        </Button>
        {delegate !== undefined && (
          <AlertDialog
            title={m.removeDelegate}
            description={m.removeDelegateBody}
            labels={{ cancel: m.cancel, confirm: m.delete }}
            trigger={
              <Button type="button" variant="ghost" disabled={!canManage}>
                {m.removeDelegate}
              </Button>
            }
            onConfirm={() =>
              void run(() => rpc.deleteUssdDelegate({ ...target, purpose, expectedVersion: delegate.version }))
            }
          />
        )}
      </div>
    </form>
  );
}

/** The bytes of a base64 text, or undefined when it is none. */
function bytesOf(text: string): Uint8Array | undefined {
  try {
    return Uint8Array.from(atob(text.replace(/\s/g, "")), (c) => c.charCodeAt(0));
  } catch {
    return undefined;
  }
}

function Keys({
  target,
  delegate,
  canManage,
  run,
}: {
  readonly target: Target;
  readonly delegate: UssdDelegate;
  readonly canManage: boolean;
  readonly run: Run;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const [use, setUse] = useState("pin");
  const [keyId, setKeyId] = useState("");
  const [publicKey, setPublicKey] = useState("");
  const bytes = bytesOf(publicKey);
  const keyUse = (u: string) => (u === "pin" ? m.usePin : m.useApproval);
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (bytes === undefined) {
      return;
    }
    if (await run(() => rpc.addInstitutionKey({ ...target, use, keyId, publicKey: bytes }))) {
      setKeyId("");
      setPublicKey("");
    }
  };
  return (
    <div className="flex flex-col gap-3">
      <h3 className="text-caption font-medium">{m.keysTitle}</h3>
      <DataTable
        caption={m.keysTitle}
        heads={[m.colUse, m.colKeyId, m.colFrom, m.colRetired, m.colActions]}
        actions={true}
        empty={m.keysEmpty}
        rows={delegate.keys.map((k) => ({
          key: k.id,
          cells: [
            keyUse(k.use),
            k.keyId,
            k.notBefore === undefined ? "" : timestampDate(k.notBefore).toLocaleDateString(),
            k.retiredAt === undefined ? "" : timestampDate(k.retiredAt).toLocaleDateString(),
            <div key="a" className="flex justify-end">
              <AlertDialog
                title={m.retireKey(k.keyId)}
                description={m.retireBody}
                labels={{ cancel: m.cancel, confirm: m.retire }}
                trigger={
                  <Button size="sm" variant="ghost" disabled={!canManage || k.retiredAt !== undefined}>
                    {m.retire}
                  </Button>
                }
                onConfirm={() => void run(() => rpc.retireInstitutionKey({ ...target, institutionKeyId: k.id }))}
              />
            </div>,
          ],
        }))}
      />
      <form className="ussd-form flex flex-col gap-3" aria-label={m.addKey} onSubmit={submit}>
        <Field label={m.colUse}>
          <Select
            label={m.colUse}
            options={[
              { value: "pin", label: m.usePin },
              { value: "approval", label: m.useApproval },
            ]}
            value={use}
            onValueChange={setUse}
          />
        </Field>
        <Field label={m.colKeyId}>
          <Input required={true} value={keyId} onChange={(e) => setKeyId(e.target.value)} />
        </Field>
        <Field label={m.publicKey} error={bytes === undefined ? m.badKey : undefined}>
          <Textarea required={true} value={publicKey} onChange={(e) => setPublicKey(e.target.value)} />
        </Field>
        <div>
          <Button type="submit" disabled={!canManage || bytes === undefined || publicKey === "" || keyId === ""}>
            {m.addKey}
          </Button>
        </div>
      </form>
    </div>
  );
}

/** The number stays in this form only: it is cleared once sent and never cached. */
function TestCall({
  target,
  canManage,
  run,
}: {
  readonly target: Target;
  readonly canManage: boolean;
  readonly run: Run;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const [msisdn, setMsisdn] = useState("");
  const [result, setResult] = useState<TestUssdDelegateResponse>();
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setResult(undefined);
    await run(async () => setResult(await rpc.testUssdDelegate({ ...target, msisdn })));
    setMsisdn("");
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.testTitle} onSubmit={submit}>
      <h3 className="text-caption font-medium">{m.testTitle}</h3>
      <p className="text-caption text-muted-foreground">{m.testNote}</p>
      <Field label={m.testNumber}>
        <Input
          type="tel"
          autoComplete="off"
          required={true}
          value={msisdn}
          onChange={(e) => setMsisdn(e.target.value)}
        />
      </Field>
      <div>
        <Button type="submit" disabled={!canManage || msisdn === ""}>
          {m.runTest}
        </Button>
      </div>
      {result !== undefined && (
        <div role="status" className="flex flex-col gap-1 text-sm">
          <StatusPill status={result.ok ? "success" : "danger"} label={result.ok ? m.testPassed : m.testFailed} />
          <ul>
            {result.steps.map((s) => (
              <li key={s.name}>
                {s.ok ? "✓" : "✗"} {s.name} {s.problem}
              </li>
            ))}
          </ul>
        </div>
      )}
    </form>
  );
}
