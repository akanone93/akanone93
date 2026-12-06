// Guide §6: the console script of RECREATE-LOCALLY.md, run as written in a Studio page inside the organisation.
// Extracted verbatim from the guide at run time; its step-ups are answered by the virtual key.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  const logs = [];
  p.on("console", (m) => logs.push(m.text()));
  const result = await p.evaluate(async () => {
    try {

  const org = location.pathname.split("/")[2];
  let csrf = "";
  const call = async (m, b) => {
    const r = await fetch(`/api/plux.v1.${m}`, { method: "POST", credentials: "same-origin", body: JSON.stringify(b),
      headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": org, ...(csrf && { "x-csrf-token": csrf }) } });
    const j = await r.json();
    if (!r.ok) throw new Error(`${m}: ${j.message}`);
    return j;
  };
  csrf = (await call("IdentityService/GetCurrentUser", {})).csrfToken;
  const stepUp = async () => {
    const b = await call("IdentityService/BeginStepUp", {});
    const c = await navigator.credentials.get({ publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(JSON.parse(b.optionsJson)) });
    const b64 = (x) => btoa(String.fromCharCode(...new Uint8Array(x)));
    await call("IdentityService/CompleteStepUp", { requestId: b.requestId, credentialId: b64(c.rawId),
      clientDataJson: b64(c.response.clientDataJSON), authenticatorData: b64(c.response.authenticatorData), signature: b64(c.response.signature) });
  };
  const app = (await call("AppService/ListApps", { organizationId: org })).apps.find((a) => a.key === "apply-register");
  const envs = Object.fromEntries((await call("AppService/ListEnvironments", { appId: app.id })).environments.map((e) => [e.key, e.id]));
  const all = ["GET", "POST", "PATCH", "DELETE"];
  const rest = ["accounts", "api", "cacheFirst", "cacheNF", "cacheNet", "cacheSWR", "campaign", "catOrgs", "donations",
    "eligibility", "featured", "listings", "me", "org", "orgs", "partner", "products", "remote", "stats", "status", "sub",
    "subs", "verify"];
  const ops = {
    payments: [{ name: "charge", methods: ["POST"], pathPrefix: "/payments", transaction: { payee: "/payee", amount: "/amount", currency: "/currency" } }],
    transfers: [{ name: "deposit", methods: ["POST"], pathPrefix: "/transfers", transaction: { payee: "/to/iban", amount: "/amount", summary: "/reference", currency: "/currency" } }],
    reliefTransfer: [{ name: "donate", methods: ["POST"], pathPrefix: "/transfers/relief", transaction: { payee: "/payee", amount: "/amount", summary: "/reference", currency: "/currency" },
      bindings: [{ key: "payeeIbanRelief", jsonPointer: "/payee", display: true, label: "Recipient" }] }],
  };
  const upstreams = [...rest.map((n) => [n, "/v1", all, n === "accounts" ? "AL2" : "AL0"]), ["payments", "/v1", all, "AL2"],
    ["transfers", "/v1", all, "AL2"], ["reliefTransfer", "/v1", all, "AL2"], ["agenda", "", ["POST"], "AL0"],
    ["speakers", "", ["POST"], "AL0"], ["workshops", "", ["POST"], "AL0"], ["programmes", "", ["POST"], "AL0"],
    ["programme", "", ["POST"], "AL0"], ["queue", "", ["GET"], "AL0"], ["regLive", "", ["GET"], "AL0"], ["runner", "", ["GET"], "AL0"]];
  await stepUp();
  let n = 0;
  for (const [env, base, priv] of [["development", "http://host.docker.internal:8090", true],
    ["staging", "https://api.apply-register.example", false], ["production", "https://api.apply-register.example", false]]) {
    for (const [name, path, methods, assurance] of upstreams) {
      if (++n % 20 === 0) await stepUp();
      await call("SecurityAdminService/CreateUpstream", { upstream: { appId: app.id, environmentId: envs[env], name, baseUrl: base + path,
        apiKey: { header: "X-AR-Gateway", secretRef: "AR_GATEWAY_KEY" }, allowPrivateAddresses: priv, allowedMethods: methods,
        requiresAssurance: assurance, operations: ops[name] ?? [] } });
      await new Promise((r) => setTimeout(r, 250));
    }
  }
  await stepUp();
  const vars = { AR_BASE: "https://api.dev.applyregister.app/v1", PROMO_EARLY_CLOSES: "1803855600",
    FEE_TABLE: '{"campus":{"bachelor":"45.00","master":"60.00","phd":"0.00"},"cityrun":{"5k":"25.00","10k":"35.00","half":"49.00","full":"69.00"},"devconf":{"standard":"199.00","student":"49.00","vip":"399.00","workshop":"79.00"},"arena":{"standing":"39.00","seated":"59.00"}}' };
  for (const [key, value] of Object.entries(vars)) await call("AppService/SetVariable", { environmentId: envs.development, key, value });
  for (const env of ["staging", "production"]) {
    await call("SecurityAdminService/SetUserIdentityProvider", { provider: { appId: app.id, environmentId: envs[env],
      issuer: "https://api.apply-register.example/auth", jwksUrl: "https://api.apply-register.example/auth/.well-known/jwks.json",
      audiences: ["apply-register"], forwardClaims: ["role", "org", "region", "segment"] } });
  }
  console.log(`done: ${n} upstreams, ${Object.keys(vars).length} variables, 2 identity providers`);

      return "finished";
    } catch (e) { return `error: ${e.message}`; }
  });
  await p.waitForTimeout(1000);
  return { result, logs: logs.slice(-5) };
};
