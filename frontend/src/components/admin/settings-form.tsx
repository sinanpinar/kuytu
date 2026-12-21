"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SelectField } from "@/components/ui/select-field";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdminAppSetting, AdminAppSettings } from "@/lib/api/admin";
import { t } from "@/lib/i18n";

const GROUPS = [
  "monetization",
  "payment",
  "content",
  "automation",
  "ads",
  "pagination",
  "auth",
  "rate_limit",
  "email",
] as const;

type Group = (typeof GROUPS)[number];

const GROUP_META: Record<Group, { title: string; description: string }> = {
  monetization: {
    title: t("admin.settingsGroups.monetization.title"),
    description: t("admin.settingsGroups.monetization.description"),
  },
  payment: {
    title: t("admin.settingsGroups.payment.title"),
    description: t("admin.settingsGroups.payment.description"),
  },
  content: {
    title: t("admin.settingsGroups.content.title"),
    description: t("admin.settingsGroups.content.description"),
  },
  automation: {
    title: t("admin.settingsGroups.automation.title"),
    description: t("admin.settingsGroups.automation.description"),
  },
  ads: {
    title: t("admin.settingsGroups.ads.title"),
    description: t("admin.settingsGroups.ads.description"),
  },
  pagination: {
    title: t("admin.settingsGroups.pagination.title"),
    description: t("admin.settingsGroups.pagination.description"),
  },
  auth: {
    title: t("admin.settingsGroups.auth.title"),
    description: t("admin.settingsGroups.auth.description"),
  },
  rate_limit: {
    title: t("admin.settingsGroups.rate_limit.title"),
    description: t("admin.settingsGroups.rate_limit.description"),
  },
  email: {
    title: t("admin.settingsGroups.email.title"),
    description: t("admin.settingsGroups.email.description"),
  },
};

function initialDrafts(settings: AdminAppSetting[]): Record<string, string> {
  const drafts: Record<string, string> = {};
  for (const setting of settings) {
    drafts[setting.key] = setting.secret ? "" : (setting.value ?? "");
  }
  return drafts;
}

function isChanged(setting: AdminAppSetting, draft: string): boolean {
  if (setting.secret) return draft.trim().length > 0;
  return draft !== (setting.value ?? "");
}

function SettingField({
  setting,
  value,
  disabled,
  onChange,
}: {
  setting: AdminAppSetting;
  value: string;
  disabled: boolean;
  onChange: (value: string) => void;
}) {
  const id = `setting-${setting.key}`;
  const hint = (
    <span className="text-xs text-muted-foreground">
      {setting.description}
      {setting.default !== null && setting.default !== "" ? (
        <> Default: {setting.default}.</>
      ) : null}
    </span>
  );

  if (setting.kind === "bool") {
    return (
      <div className="flex flex-col gap-1.5">
        <label className="flex items-center gap-2 text-sm font-medium">
          <Checkbox
            checked={value === "true"}
            onCheckedChange={(checked) => onChange(checked === true ? "true" : "false")}
            disabled={disabled}
            aria-label={setting.label}
          />
          {setting.label}
        </label>
        {hint}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{setting.label}</Label>
      {setting.kind === "select" ? (
        <SelectField
          id={id}
          value={value}
          options={(setting.choices ?? []).map((choice) => ({ value: choice, label: choice }))}
          onChange={onChange}
          disabled={disabled}
        />
      ) : setting.secret ? (
        <Input
          id={id}
          type="password"
          autoComplete="new-password"
          value={value}
          placeholder={
            setting.secret.configured
              ? (setting.secret.masked ?? t("admin.integrationSecretConfigured"))
              : t("admin.integrationSecretEmpty")
          }
          onChange={(event) => onChange(event.target.value)}
          disabled={disabled}
        />
      ) : (
        <Input
          id={id}
          type={
            setting.kind === "email"
              ? "email"
              : setting.kind === "int" || setting.kind === "decimal"
                ? "number"
                : "text"
          }
          step={setting.kind === "decimal" ? "any" : undefined}
          min={
            setting.kind === "int" || setting.kind === "decimal"
              ? (setting.min ?? undefined)
              : undefined
          }
          max={
            setting.kind === "int" || setting.kind === "decimal"
              ? (setting.max ?? undefined)
              : undefined
          }
          inputMode={setting.kind === "int" || setting.kind === "decimal" ? "decimal" : undefined}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          disabled={disabled}
        />
      )}
      {setting.secret ? (
        <span className="text-xs text-muted-foreground">
          {t("admin.integrationSecretHint")} {setting.description}
        </span>
      ) : (
        hint
      )}
    </div>
  );
}

export function SettingsForm({ initial }: { initial: AdminAppSettings }) {
  const router = useRouter();
  const [saved, setSaved] = useState(initial.settings);
  const [drafts, setDrafts] = useState(() => initialDrafts(initial.settings));
  const [pending, setPending] = useState(false);

  const changed = saved.filter((setting) => isChanged(setting, drafts[setting.key] ?? ""));

  function update(key: string, value: string) {
    setDrafts((current) => ({ ...current, [key]: value }));
  }

  async function save() {
    if (changed.length === 0) return;
    setPending(true);
    const values: Record<string, string> = {};
    for (const setting of changed) {
      values[setting.key] = drafts[setting.key] ?? "";
    }
    const { data, error, response } = await browserApi.PUT("/api/v1/admin/settings", {
      body: { values },
    });
    setPending(false);
    if (!response.ok || !data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    setSaved(data.settings);
    setDrafts(initialDrafts(data.settings));
    toast.success(t("admin.settingsSaved"));
    router.refresh();
  }

  return (
    <div className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border p-(--density-inset)">
        <div className="flex flex-col gap-1">
          <h3 className="font-heading text-lg font-medium">{t("admin.settingsTitle")}</h3>
          <p className="text-sm text-muted-foreground">{t("admin.settingsDescription")}</p>
        </div>
        <Button onClick={() => void save()} disabled={pending || changed.length === 0}>
          {pending
            ? t("admin.settingsSaving")
            : changed.length > 0
              ? `${t("admin.save")} (${changed.length})`
              : t("admin.save")}
        </Button>
      </div>

      {GROUPS.map((group) => {
        const items = saved.filter((setting) => setting.group === group);
        if (items.length === 0) return null;
        const meta = GROUP_META[group];
        return (
          <section
            key={group}
            className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)"
          >
            <div className="flex flex-col gap-1">
              <h3 className="font-heading text-base font-medium">{meta.title}</h3>
              <p className="text-sm text-muted-foreground">{meta.description}</p>
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              {items.map((setting) => (
                <SettingField
                  key={setting.key}
                  setting={setting}
                  value={drafts[setting.key] ?? ""}
                  disabled={pending}
                  onChange={(value) => update(setting.key, value)}
                />
              ))}
            </div>
            {group === "email" ? (
              <p className="text-xs text-muted-foreground">{t("admin.emailPolicyNote")}</p>
            ) : null}
          </section>
        );
      })}

      <div className="flex justify-end">
        <Button onClick={() => void save()} disabled={pending || changed.length === 0}>
          {pending ? t("admin.settingsSaving") : t("admin.save")}
        </Button>
      </div>
    </div>
  );
}
