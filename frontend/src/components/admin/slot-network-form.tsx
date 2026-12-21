"use client";

import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SelectField } from "@/components/ui/select-field";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdPlacement } from "@/lib/api/admin";
import { t } from "@/lib/i18n";

/** The providers this build renders. Kept in step with `service::ads_network::PROVIDERS`. */
const PROVIDERS = ["exoclick", "url"] as const;

/** `728×90` — the multiplication sign, not an `x`, because it is read as a size. */
function boxLabel(width: number, height: number): string {
  return `${width}×${height}`;
}

/** The value the select uses for "no network in this slot". */
const NONE = "";

/**
 * One row per placement: which network fills it, its two zones, and whether it serves at all.
 *
 * Everything here is a database column (ADR-129), so an operator never edits `.env` over SSH to
 * change a zone and never needs a deploy to switch a slot off. Two details that matter:
 *
 * - **An empty provider is a real choice**, not "unset": it means the slot shows no network ad,
 *   which is how a slot's network is removed without deactivating the slot itself.
 * - **The zone fields are validated by the server**, and a rejected save names the field, so a
 *   typo lands on this form rather than on a reader's page.
 */
export function SlotNetworkForm({ placements }: { placements: AdPlacement[] }) {
  return (
    <div className="flex flex-col gap-4">
      {placements.map((placement) => (
        <SlotRow key={placement.id} placement={placement} placements={placements} />
      ))}
    </div>
  );
}

/**
 * One zone id that this row and another placement both point at (ADR-142).
 *
 * The network reports per zone, so a zone shared between two placements cannot tell the operator
 * which placement earned a click — and two slots of the same page that fall back to it would be
 * deduplicated rather than counted twice. The hint is advisory: the server still saves what the
 * operator asks for.
 */
type SharedZone = { zone: string; placements: string[] };

function sharedZones(
  placement: AdPlacement,
  zones: readonly string[],
  placements: readonly AdPlacement[],
): SharedZone[] {
  const found: SharedZone[] = [];
  for (const raw of zones) {
    const zone = raw.trim();
    if (zone === "" || found.some((entry) => entry.zone === zone)) continue;
    const others = placements
      .filter(
        (other) =>
          other.id !== placement.id &&
          other.is_active &&
          [other.zone_id, other.zone_id_mid, other.zone_id_mobile].includes(zone),
      )
      .map((other) => `${other.name} (${other.location})`);
    if (others.length > 0) found.push({ zone, placements: others });
  }
  return found;
}

function SlotRow({ placement, placements }: { placement: AdPlacement; placements: AdPlacement[] }) {
  const router = useRouter();
  const [provider, setProvider] = useState(placement.provider ?? NONE);
  const [zone, setZone] = useState(placement.zone_id ?? "");
  const [zoneMid, setZoneMid] = useState(placement.zone_id_mid ?? "");
  const [zoneMobile, setZoneMobile] = useState(placement.zone_id_mobile ?? "");
  const [active, setActive] = useState(placement.is_active);
  const [pending, setPending] = useState(false);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const shared = useMemo(
    () => sharedZones(placement, [zone, zoneMid, zoneMobile], placements),
    [placement, zone, zoneMid, zoneMobile, placements],
  );

  // The server owns the boxes (`service::ads_network::PLACEMENT_GEOMETRY`) and publishes them on the
  // placement, so this form prints the truth rather than a copy that drifts (ADR-131/135).
  const {
    width,
    height,
    width_mid: widthMid,
    height_mid: heightMid,
    width_mobile: widthMobile,
    height_mobile: heightMobile,
  } = placement;
  const wide =
    width !== null && width !== undefined && height !== null && height !== undefined
      ? boxLabel(width, height)
      : null;
  const mid =
    widthMid !== null && widthMid !== undefined && heightMid !== null && heightMid !== undefined
      ? boxLabel(widthMid, heightMid)
      : null;
  const narrow =
    widthMobile !== null &&
    widthMobile !== undefined &&
    heightMobile !== null &&
    heightMobile !== undefined
      ? boxLabel(widthMobile, heightMobile)
      : null;
  const zoneLabel = provider === "url" ? t("admin.targetUrl") : t("admin.networkZone");
  const hint =
    wide && narrow
      ? t(
          mid
            ? "admin.networkZoneHintTiered"
            : provider === "url"
              ? "admin.networkZoneHintUrl"
              : "admin.networkZoneHint",
        )
          .replace("{wide}", wide)
          .replace("{mid}", mid ?? "")
          .replace("{narrow}", narrow)
      : null;
  // A slot with no phone zone cannot serve a phone: the server builds the phone URL from the
  // narrow box, so there is nothing to render below 768 px until this is filled in.
  const mobileMissing = provider !== NONE && zoneMobile === "" && wide !== null;

  async function save(next: { active?: boolean } = {}) {
    setPending(true);
    setFieldError(null);

    // An empty string CLEARS the column; omitting the key leaves it alone. The server keeps the
    // two apart, which is what lets a slot's network be removed without touching its on/off state.
    const { error, response } = await browserApi.PATCH(
      "/api/v1/admin/ad-placements/{placement_id}",
      {
        params: { path: { placement_id: placement.id } },
        body: {
          provider: provider === NONE ? null : provider,
          zone_id: provider === NONE || zone === "" ? null : zone,
          zone_id_mid: provider === NONE || zoneMid === "" ? null : zoneMid,
          zone_id_mobile: provider === NONE || zoneMobile === "" ? null : zoneMobile,
          ...(next.active === undefined ? {} : { is_active: next.active }),
        },
      },
    );

    setPending(false);
    if (!response.ok) {
      const failure = mutationFailure(response, error);
      setFieldError(failure.message);
      toast.error(failure.message);
      return;
    }

    if (next.active !== undefined) setActive(next.active);
    toast.success(t("admin.networkSaved"));
    router.refresh();
  }

  return (
    <div className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex flex-wrap items-center gap-2 text-sm">
          <span className="font-mono">{placement.name}</span>
          <span className="text-muted-foreground">{placement.location}</span>
          <Badge variant={active ? "default" : "outline"}>
            {active ? t("admin.slotActive") : t("admin.slotInactive")}
          </Badge>
        </span>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={pending}
          onClick={() => void save({ active: !active })}
        >
          {active ? t("admin.networkToggleOff") : t("admin.networkToggleOn")}
        </Button>
      </div>

      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`slot-provider-${placement.id}`}>{t("admin.networkProvider")}</Label>
          <SelectField
            id={`slot-provider-${placement.id}`}
            value={provider}
            onChange={setProvider}
            options={[
              { value: NONE, label: t("admin.networkNone") },
              ...PROVIDERS.map((value) => ({ value, label: value })),
            ]}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`slot-zone-${placement.id}`}>
            {zoneLabel}
            {wide ? <span className="font-normal text-muted-foreground"> · {wide}</span> : null}
          </Label>
          <Input
            id={`slot-zone-${placement.id}`}
            value={zone}
            onChange={(event) => setZone(event.target.value)}
            disabled={provider === NONE}
            placeholder={provider === "url" ? "https://…" : t("admin.networkZonePlaceholder")}
            autoComplete="off"
          />
        </div>
        {mid ? (
          <div className="flex flex-col gap-1.5">
            <Label htmlFor={`slot-zone-mid-${placement.id}`}>
              {t("admin.networkZoneMid")}
              <span className="font-normal text-muted-foreground"> · {mid}</span>
            </Label>
            <Input
              id={`slot-zone-mid-${placement.id}`}
              value={zoneMid}
              onChange={(event) => setZoneMid(event.target.value)}
              disabled={provider === NONE}
              placeholder={provider === "url" ? "https://…" : t("admin.networkZonePlaceholder")}
              autoComplete="off"
            />
          </div>
        ) : null}
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`slot-zone-mobile-${placement.id}`}>
            {t("admin.networkZoneMobile")}
            {narrow ? <span className="font-normal text-muted-foreground"> · {narrow}</span> : null}
          </Label>
          <Input
            id={`slot-zone-mobile-${placement.id}`}
            value={zoneMobile}
            onChange={(event) => setZoneMobile(event.target.value)}
            disabled={provider === NONE}
            placeholder={provider === "url" ? "https://…" : t("admin.networkZonePlaceholder")}
            autoComplete="off"
          />
        </div>
        <div className="flex items-end">
          <Button type="button" disabled={pending} onClick={() => void save()}>
            {t("admin.networkSave")}
          </Button>
        </div>
      </div>

      {hint ? <p className="text-xs text-muted-foreground">{hint}</p> : null}
      {shared.map((entry) => (
        <p key={entry.zone} className="text-xs text-amber-600 dark:text-amber-500">
          {t("admin.networkZoneShared")
            .replace("{zone}", entry.zone)
            .replace("{placements}", entry.placements.join(", "))}
        </p>
      ))}
      {mobileMissing && wide && narrow ? (
        <p className="text-xs text-amber-600 dark:text-amber-500">
          {t("admin.networkMobileMissing").replace("{wide}", wide).replace("{narrow}", narrow)}
        </p>
      ) : null}
      {fieldError ? (
        <p role="alert" className="text-xs text-destructive">
          {fieldError}
        </p>
      ) : null}
    </div>
  );
}
