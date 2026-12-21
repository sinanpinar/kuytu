"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdminIntegrationSettings } from "@/lib/api/admin";
import type { components } from "@/lib/api/types";
import { t } from "@/lib/i18n";
import type { MessagePath } from "@/lib/i18n";

const WEBHOOK_FIELDS = [
  ["story_submitted", "admin.integrationWebhookStorySubmitted"],
  ["chapter_submitted", "admin.integrationWebhookChapterSubmitted"],
  ["report_created", "admin.integrationWebhookReportCreated"],
  ["user_report_threshold", "admin.integrationWebhookUserReportThreshold"],
  ["story_generation_requested", "admin.integrationWebhookStoryGenerationRequested"],
] as const;

type IntegrationName = AdminIntegrationSettings["service"];
type IntegrationSettingsUpdate = components["schemas"]["IntegrationUpdate"];
type WebhookName = (typeof WEBHOOK_FIELDS)[number][0];
type Draft = {
  enabled: boolean;
  baseUrl: string;
  ipnCallbackUrl: string;
  apiKey: string;
  webhookSecret: string;
  webhookUrls: Record<WebhookName, string>;
  deliveryMaxAttempts: string;
  deliveryBatchSize: string;
  deliveryTimeoutSeconds: string;
  requestTimeoutSeconds: string;
  host: string;
  port: string;
  username: string;
  password: string;
  fromEmail: string;
  websiteId: string;
  collectUrl: string;
};

/** A draft key that an input renders, so an error can be shown next to that input. */
type DraftField = Exclude<keyof Draft, "webhookUrls"> | WebhookName;

/** Backend request field → the draft key whose input renders it. */
const DRAFT_FIELD_BY_BACKEND_FIELD: Record<string, DraftField> = {
  enabled: "enabled",
  base_url: "baseUrl",
  ipn_callback_url: "ipnCallbackUrl",
  api_key: "apiKey",
  webhook_secret: "webhookSecret",
  delivery_max_attempts: "deliveryMaxAttempts",
  delivery_batch_size: "deliveryBatchSize",
  delivery_timeout_seconds: "deliveryTimeoutSeconds",
  request_timeout_seconds: "requestTimeoutSeconds",
  host: "host",
  port: "port",
  username: "username",
  password: "password",
  from_email: "fromEmail",
  website_id: "websiteId",
  collect_url: "collectUrl",
};

/**
 * Map the field a 422 named to the input that renders it. n8n stores one row per webhook
 * (`webhook_chapter_submitted`) and the form keys them by bare name (`chapter_submitted`).
 * A name this form does not render returns null and the toast stays the only feedback.
 */
function resolveDraftField(field: string | undefined): DraftField | null {
  if (!field) return null;
  const direct = DRAFT_FIELD_BY_BACKEND_FIELD[field];
  if (direct) return direct;
  const name = field.startsWith("webhook_") ? field.slice("webhook_".length) : "";
  return WEBHOOK_FIELDS.some(([webhookName]) => webhookName === name)
    ? (name as WebhookName)
    : null;
}

/** The visible label of a rejected input, so the toast can name it instead of saying "a value". */
const LABEL_BY_DRAFT_FIELD: Partial<Record<DraftField, MessagePath>> = {
  host: "admin.integrationSmtpHost",
  port: "admin.integrationSmtpPort",
  username: "admin.integrationSmtpUsername",
  password: "admin.integrationSmtpPassword",
  fromEmail: "admin.integrationSmtpFromEmail",
  baseUrl: "admin.integrationBaseUrl",
  websiteId: "admin.integrationUmamiWebsiteId",
  collectUrl: "admin.integrationUmamiCollectUrl",
  ipnCallbackUrl: "admin.integrationIpnUrl",
  apiKey: "admin.integrationApiKey",
  webhookSecret: "admin.integrationWebhookSecret",
  deliveryMaxAttempts: "admin.integrationMaxAttempts",
  deliveryBatchSize: "admin.integrationBatchSize",
  deliveryTimeoutSeconds: "admin.integrationTimeoutSeconds",
  requestTimeoutSeconds: "admin.integrationTimeoutSeconds",
};

/** A dot after a label whose value the API requires before the integration may be enabled. */
function RequiredMark() {
  return (
    <span
      aria-hidden="true"
      title={t("admin.integrationRequiredToEnable")}
      className="ml-1 text-[color:var(--destructive)]"
    >
      *
    </span>
  );
}

/** The inline copy under an input the backend rejected. */
function FieldError({ show }: { show: boolean }) {
  if (!show) return null;
  return (
    <p className="text-xs text-[color:var(--destructive)]" role="alert">
      {t("admin.integrationFieldInvalid")}
    </p>
  );
}

function createDraft(value: AdminIntegrationSettings): Draft {
  const webhookUrls = value.webhook_urls ?? {};
  return {
    enabled: value.enabled,
    baseUrl: value.base_url ?? "",
    ipnCallbackUrl: value.ipn_callback_url ?? "",
    apiKey: "",
    webhookSecret: "",
    webhookUrls: {
      story_submitted: webhookUrls.story_submitted ?? "",
      chapter_submitted: webhookUrls.chapter_submitted ?? "",
      report_created: webhookUrls.report_created ?? "",
      user_report_threshold: webhookUrls.user_report_threshold ?? "",
      story_generation_requested: webhookUrls.story_generation_requested ?? "",
    },
    deliveryMaxAttempts: String(value.delivery_max_attempts ?? 8),
    deliveryBatchSize: String(value.delivery_batch_size ?? 50),
    deliveryTimeoutSeconds: String(value.delivery_timeout_seconds ?? 10),
    requestTimeoutSeconds: String(value.request_timeout_seconds ?? 15),
    host: value.host ?? "",
    port: String(value.port ?? 587),
    username: value.username ?? "",
    password: "",
    fromEmail: value.from_email ?? "",
    websiteId: value.website_id ?? "",
    collectUrl: value.collect_url ?? "",
  };
}

function SecretInput({
  id,
  label,
  configured,
  value,
  disabled,
  invalid,
  onChange,
  dataField,
}: {
  id: string;
  label: string;
  configured: boolean;
  value: string;
  disabled: boolean;
  invalid: boolean;
  onChange: (value: string) => void;
  dataField?: string;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-integration-field={dataField}
        type="password"
        autoComplete="new-password"
        value={value}
        placeholder={
          configured ? t("admin.integrationSecretConfigured") : t("admin.integrationSecretEmpty")
        }
        onChange={(event) => onChange(event.target.value)}
        disabled={disabled}
        aria-invalid={invalid}
      />
      <span className="text-xs text-muted-foreground">{t("admin.integrationSecretHint")}</span>
      <FieldError show={invalid} />
    </div>
  );
}

function IntegrationCard({ initial }: { initial: AdminIntegrationSettings }) {
  const router = useRouter();
  const [saved, setSaved] = useState(initial);
  const [draft, setDraft] = useState(() => createDraft(initial));
  const [dirty, setDirty] = useState(false);
  const [pending, setPending] = useState<"save" | "test" | null>(null);
  // The input a rejected save named: a 422 only says "check the highlighted values", so without
  // this the reader has no idea which of thirteen fields the sentence is about.
  const [invalidField, setInvalidField] = useState<DraftField | null>(null);

  function update(patch: Partial<Draft>) {
    setDraft((current) => ({ ...current, ...patch }));
    setDirty(true);
    setInvalidField(null);
  }

  async function save() {
    // A number input the operator never touched sends 0, which the API now refuses. Catching it
    // here names the field immediately instead of after a round trip (B-87).
    if (saved.service === "smtp") {
      const port = Number(draft.port);
      if (!Number.isInteger(port) || port < 1 || port > 65535) {
        setInvalidField("port");
        toast.error(t("admin.integrationPortInvalid"));
        return;
      }
    }

    setPending("save");
    const body = {
      enabled: draft.enabled,
      api_key: draft.apiKey,
      webhook_secret: draft.webhookSecret,
      ...(saved.service === "n8n"
        ? {
            base_url: draft.baseUrl || null,
            webhook_urls: draft.webhookUrls,
            delivery_max_attempts: Number(draft.deliveryMaxAttempts),
            delivery_batch_size: Number(draft.deliveryBatchSize),
            delivery_timeout_seconds: Number(draft.deliveryTimeoutSeconds),
          }
        : saved.service === "nowpayments"
          ? {
              base_url: draft.baseUrl || null,
              // Empty clears it: the hint promises "leave empty for the account-level URL".
              ipn_callback_url: draft.ipnCallbackUrl,
              request_timeout_seconds: Number(draft.requestTimeoutSeconds),
            }
          : saved.service === "umami"
            ? {
                base_url: draft.baseUrl || null,
                website_id: draft.websiteId,
                // Empty means "use the provider's own collection host".
                collect_url: draft.collectUrl,
              }
            : {
                host: draft.host,
                port: Number(draft.port),
                username: draft.username,
                password: draft.password,
                from_email: draft.fromEmail,
              }),
    } satisfies IntegrationSettingsUpdate;
    const { data, error, response } = await browserApi.PUT(
      "/api/v1/admin/integrations/{integration}",
      { params: { path: { integration: saved.service } }, body },
    );
    setPending(null);
    if (!response.ok || !data) {
      const failure = mutationFailure(response, error);
      const field = resolveDraftField(failure.field);
      setInvalidField(field);
      // The API names the offending key; say which input that is, because the generic sentence
      // ("check the highlighted values") is useless when the highlight is a thin red border (B-87).
      const labelKey = field ? LABEL_BY_DRAFT_FIELD[field] : undefined;
      toast.error(failure.message, {
        description: labelKey
          ? t("admin.integrationRequiredField", { field: t(labelKey) })
          : undefined,
      });
      if (field) {
        document.querySelector<HTMLElement>(`[data-integration-field="${field}"]`)?.focus();
      }
      return;
    }

    setSaved(data);
    setDraft(createDraft(data));
    setDirty(false);
    setInvalidField(null);
    toast.success(t("admin.integrationSaved"));
    router.refresh();
  }

  async function testConnection() {
    setPending("test");
    const { data, error, response } = await browserApi.POST(
      "/api/v1/admin/integrations/{integration}/test",
      { params: { path: { integration: saved.service } } },
    );
    setPending(null);
    if (!response.ok || !data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    // The probe reports what it could actually verify: it cannot prove the IPN secret, and
    // saying so beats a green tick that lies. Analytics is the opposite case — it proves both the
    // script and the beacon, by writing one real pageview — so the message says that out loud.
    if (data.pageview_accepted) {
      toast.success(t("admin.integrationUmamiConnected"), {
        description: data.detail ?? undefined,
      });
      return;
    }
    if (data.detail) {
      toast.success(t("admin.integrationConnected"), { description: data.detail });
      return;
    }
    toast.success(t("admin.integrationConnected"));
  }

  const disabled = pending !== null;
  const serviceLabel =
    saved.service === "n8n"
      ? t("admin.integrationN8n")
      : saved.service === "nowpayments"
        ? t("admin.integrationNowPayments")
        : saved.service === "umami"
          ? t("admin.integrationUmami")
          : t("admin.integrationSmtp");

  return (
    <article className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h3 className="font-heading text-lg font-medium">{serviceLabel}</h3>
          <p className="text-sm text-muted-foreground">
            {saved.service === "n8n"
              ? t("admin.integrationN8nDescription")
              : saved.service === "nowpayments"
                ? t("admin.integrationNowPaymentsDescription")
                : saved.service === "umami"
                  ? t("admin.integrationUmamiDescription")
                  : t("admin.integrationSmtpDescription")}
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox
            checked={draft.enabled}
            onCheckedChange={(checked) => update({ enabled: checked === true })}
            disabled={disabled}
          />
          {draft.enabled ? t("admin.enabled") : t("admin.disabled")}
        </label>
      </div>
      <FieldError show={invalidField === "enabled"} />

      {saved.service === "smtp" ? (
        <div className="grid gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="smtp-host">
              {t("admin.integrationSmtpHost")}
              <RequiredMark />
            </Label>
            <Input
              id="smtp-host"
              data-integration-field="host"
              value={draft.host}
              onChange={(event) => update({ host: event.target.value })}
              placeholder="smtp.example.com"
              disabled={disabled}
              aria-invalid={invalidField === "host"}
            />
            <FieldError show={invalidField === "host"} />
          </div>
          <NumberInput
            id="smtp-port"
            label={t("admin.integrationSmtpPort")}
            value={draft.port}
            disabled={disabled}
            invalid={invalidField === "port"}
            onChange={(port) => update({ port })}
            dataField="port"
          />
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="smtp-username">{t("admin.integrationSmtpUsername")}</Label>
            <Input
              id="smtp-username"
              data-integration-field="username"
              value={draft.username}
              onChange={(event) => update({ username: event.target.value })}
              autoComplete="off"
              disabled={disabled}
              aria-invalid={invalidField === "username"}
            />
            <span className="text-xs text-muted-foreground">
              {t("admin.integrationSmtpUsernameHint")}
            </span>
            <FieldError show={invalidField === "username"} />
          </div>
          <SecretInput
            id="smtp-password"
            label={t("admin.integrationSmtpPassword")}
            configured={saved.password?.configured ?? false}
            value={draft.password}
            disabled={disabled}
            invalid={invalidField === "password"}
            onChange={(password) => update({ password })}
            dataField="password"
          />
          <div className="flex flex-col gap-1.5 sm:col-span-2">
            <Label htmlFor="smtp-from-email">
              {t("admin.integrationSmtpFromEmail")}
              <RequiredMark />
            </Label>
            <Input
              id="smtp-from-email"
              data-integration-field="fromEmail"
              type="email"
              value={draft.fromEmail}
              onChange={(event) => update({ fromEmail: event.target.value })}
              placeholder="noreply@example.com"
              disabled={disabled}
              aria-invalid={invalidField === "fromEmail"}
            />
            <span className="text-xs text-muted-foreground">
              {t("admin.integrationSmtpFromEmailHint")}
            </span>
            <FieldError show={invalidField === "fromEmail"} />
          </div>
        </div>
      ) : saved.service === "umami" ? (
        <div className="grid gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="umami-base-url">{t("admin.integrationUmamiBaseUrl")}</Label>
            <Input
              id="umami-base-url"
              type="url"
              value={draft.baseUrl}
              onChange={(event) => update({ baseUrl: event.target.value })}
              placeholder="https://cloud.umami.is"
              disabled={disabled}
              aria-invalid={invalidField === "baseUrl"}
            />
            <span className="text-xs text-muted-foreground">
              {t("admin.integrationUmamiBaseUrlHint")}
            </span>
            <FieldError show={invalidField === "baseUrl"} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="umami-website-id">{t("admin.integrationUmamiWebsiteId")}</Label>
            <Input
              id="umami-website-id"
              value={draft.websiteId}
              onChange={(event) => update({ websiteId: event.target.value })}
              placeholder="00000000-0000-0000-0000-000000000000"
              disabled={disabled}
              aria-invalid={invalidField === "websiteId"}
            />
            <span className="text-xs text-muted-foreground">
              {t("admin.integrationUmamiWebsiteIdHint")}
            </span>
            <FieldError show={invalidField === "websiteId"} />
          </div>
          <div className="flex flex-col gap-1.5 sm:col-span-2">
            <Label htmlFor="umami-collect-url">{t("admin.integrationUmamiCollectUrl")}</Label>
            <Input
              id="umami-collect-url"
              type="url"
              value={draft.collectUrl}
              onChange={(event) => update({ collectUrl: event.target.value })}
              placeholder={t("admin.integrationUmamiCollectUrlPlaceholder")}
              disabled={disabled}
              aria-invalid={invalidField === "collectUrl"}
            />
            <span className="text-xs text-muted-foreground">
              {t("admin.integrationUmamiCollectUrlHint")}
            </span>
            <FieldError show={invalidField === "collectUrl"} />
          </div>
        </div>
      ) : (
        <div className="grid gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor={`${saved.service}-base-url`}>{t("admin.integrationBaseUrl")}</Label>
            <Input
              id={`${saved.service}-base-url`}
              type="url"
              value={draft.baseUrl}
              onChange={(event) => update({ baseUrl: event.target.value })}
              placeholder="https://"
              disabled={disabled}
              aria-invalid={invalidField === "baseUrl"}
            />
            <FieldError show={invalidField === "baseUrl"} />
          </div>
          {saved.service === "nowpayments" ? (
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="nowpayments-ipn-url">{t("admin.integrationIpnUrl")}</Label>
              <Input
                id="nowpayments-ipn-url"
                type="url"
                value={draft.ipnCallbackUrl}
                onChange={(event) => update({ ipnCallbackUrl: event.target.value })}
                placeholder="https://"
                disabled={disabled}
                aria-invalid={invalidField === "ipnCallbackUrl"}
              />
              <span className="text-xs text-muted-foreground">
                {t("admin.integrationIpnUrlHint")}
              </span>
              <FieldError show={invalidField === "ipnCallbackUrl"} />
            </div>
          ) : null}
          <SecretInput
            id={`${saved.service}-api-key`}
            label={t("admin.integrationApiKey")}
            configured={saved.api_key?.configured ?? false}
            value={draft.apiKey}
            disabled={disabled}
            invalid={invalidField === "apiKey"}
            onChange={(apiKey) => update({ apiKey })}
          />
          <SecretInput
            id={`${saved.service}-webhook-secret`}
            label={t("admin.integrationWebhookSecret")}
            configured={saved.webhook_secret?.configured ?? false}
            value={draft.webhookSecret}
            disabled={disabled}
            invalid={invalidField === "webhookSecret"}
            onChange={(webhookSecret) => update({ webhookSecret })}
          />
        </div>
      )}

      {saved.service === "n8n" ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2">
            {WEBHOOK_FIELDS.map(([name, label]) => (
              <div key={name} className="flex flex-col gap-1.5">
                <Label htmlFor={`n8n-${name}`}>{t(label)}</Label>
                <Input
                  id={`n8n-${name}`}
                  type="url"
                  value={draft.webhookUrls[name]}
                  onChange={(event) =>
                    update({
                      webhookUrls: { ...draft.webhookUrls, [name]: event.target.value },
                    })
                  }
                  placeholder="https://"
                  disabled={disabled}
                  aria-invalid={invalidField === name}
                />
                <FieldError show={invalidField === name} />
              </div>
            ))}
          </div>
          <details className="rounded-lg border border-border p-3">
            <summary className="cursor-pointer text-sm font-medium">
              {t("admin.integrationAdvanced")}
            </summary>
            <div className="mt-3 grid gap-3 sm:grid-cols-3">
              <NumberInput
                id="n8n-max-attempts"
                label={t("admin.integrationMaxAttempts")}
                value={draft.deliveryMaxAttempts}
                disabled={disabled}
                invalid={invalidField === "deliveryMaxAttempts"}
                onChange={(deliveryMaxAttempts) => update({ deliveryMaxAttempts })}
              />
              <NumberInput
                id="n8n-batch-size"
                label={t("admin.integrationBatchSize")}
                value={draft.deliveryBatchSize}
                disabled={disabled}
                invalid={invalidField === "deliveryBatchSize"}
                onChange={(deliveryBatchSize) => update({ deliveryBatchSize })}
              />
              <NumberInput
                id="n8n-timeout"
                label={t("admin.integrationTimeoutSeconds")}
                value={draft.deliveryTimeoutSeconds}
                disabled={disabled}
                invalid={invalidField === "deliveryTimeoutSeconds"}
                onChange={(deliveryTimeoutSeconds) => update({ deliveryTimeoutSeconds })}
              />
            </div>
          </details>
        </>
      ) : saved.service === "umami" ? (
        <p className="text-xs text-muted-foreground">{t("admin.integrationUmamiTestNote")}</p>
      ) : (
        <details className="rounded-lg border border-border p-3">
          <summary className="cursor-pointer text-sm font-medium">
            {t("admin.integrationAdvanced")}
          </summary>
          <div className="mt-3 max-w-sm">
            <NumberInput
              id="nowpayments-timeout"
              label={t("admin.integrationTimeoutSeconds")}
              value={draft.requestTimeoutSeconds}
              disabled={disabled}
              invalid={invalidField === "requestTimeoutSeconds"}
              onChange={(requestTimeoutSeconds) => update({ requestTimeoutSeconds })}
            />
          </div>
        </details>
      )}

      {saved.service === "smtp" ? (
        <>
          {draft.enabled &&
          draft.username.trim() !== "" &&
          !(saved.password?.configured ?? false) ? (
            <p className="text-xs text-[color:var(--destructive)]">
              {t("admin.emailIncompleteNote")}
            </p>
          ) : null}
          {!draft.enabled && draft.host.trim() !== "" ? (
            <p className="text-xs text-muted-foreground">{t("admin.emailConsoleNote")}</p>
          ) : null}
          <EmailTestPanel disabled={disabled} unsaved={dirty} />
        </>
      ) : null}

      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => void save()} disabled={disabled || !dirty}>
          {pending === "save" ? t("admin.integrationSaving") : t("admin.save")}
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => void testConnection()}
          disabled={disabled || dirty}
        >
          {pending === "test" ? t("admin.integrationTesting") : t("admin.integrationTest")}
        </Button>
        {dirty ? (
          <span className="self-center text-xs text-muted-foreground">
            {t("admin.integrationSaveBeforeTest")}
          </span>
        ) : null}
      </div>
    </article>
  );
}

function NumberInput({
  id,
  label,
  value,
  disabled,
  invalid,
  onChange,
  dataField,
}: {
  id: string;
  label: string;
  value: string;
  disabled: boolean;
  invalid: boolean;
  onChange: (value: string) => void;
  dataField?: string;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-integration-field={dataField}
        type="number"
        min={1}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        disabled={disabled}
        aria-invalid={invalid}
      />
      <FieldError show={invalid} />
    </div>
  );
}

/**
 * Only a real message proves the sender address; the connection probe stops at the login.
 * The message goes to the signed-in admin, so this cannot be used to mail anyone else.
 */
function EmailTestPanel({ disabled, unsaved }: { disabled: boolean; unsaved: boolean }) {
  const [pending, setPending] = useState(false);

  async function sendTest() {
    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/integrations/smtp/test-email");
    setPending(false);
    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(t("admin.emailTestSent"));
  }

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border p-3">
      <p className="text-xs text-muted-foreground">{t("admin.emailTestNote")}</p>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          size="sm"
          variant="outline"
          onClick={() => void sendTest()}
          disabled={disabled || pending || unsaved}
        >
          {pending ? t("admin.emailTesting") : t("admin.emailTest")}
        </Button>
        {unsaved ? (
          <span className="text-xs text-muted-foreground">{t("admin.emailTestUnsaved")}</span>
        ) : null}
      </div>
    </div>
  );
}

export function IntegrationsForm({ integrations }: { integrations: AdminIntegrationSettings[] }) {
  const integrationsByName = new Map(
    integrations.map((integration) => [integration.service, integration]),
  );
  const services: IntegrationName[] = ["n8n", "nowpayments", "smtp", "umami"];
  return (
    <div className="flex flex-col gap-(--density-gap)">
      {services.map((service) => {
        const settings = integrationsByName.get(service);
        return settings ? <IntegrationCard key={service} initial={settings} /> : null;
      })}
    </div>
  );
}
