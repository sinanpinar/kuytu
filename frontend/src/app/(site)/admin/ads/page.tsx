import type { Metadata } from "next";

import { CampaignForm, FlushCountersButton } from "@/components/admin/campaign-form";
import { CampaignRowActions } from "@/components/admin/campaign-row-actions";
import { SlotNetworkForm } from "@/components/admin/slot-network-form";
import { Pager } from "@/components/pagination/pager";
import { Badge } from "@/components/ui/badge";
import { getAdCampaigns, getAdPlacements } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-116). */
const PAGE_SIZE = 50;

type Props = { searchParams: Promise<{ placement_id?: string; skip?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.adsTitle"), t("admin.adsDescription"), "/admin/ads");
}

export default async function AdminAdsPage({ searchParams }: Props) {
  const raw = await searchParams;
  const placementId = Number.parseInt(raw.placement_id ?? "", 10);
  const placementFilter = Number.isFinite(placementId) ? placementId : undefined;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const [placements, campaignPage] = await Promise.all([
    token ? getAdPlacements(token) : Promise.resolve([]),
    token
      ? getAdCampaigns(token, { placementId: placementFilter, skip, limit: PAGE_SIZE })
      : Promise.resolve({ campaigns: [], total: null }),
  ]);
  const campaigns = campaignPage.campaigns;

  const pastLastPage = campaigns.length === 0 && skip > 0;
  const range =
    campaignPage.total === null || campaigns.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + campaigns.length))
          .replace("{total}", formatNumber(campaignPage.total));

  return (
    <section className="flex flex-col gap-(--density-section)">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">{t("admin.adsTitle")}</h2>
          <p className="text-sm text-muted-foreground">{t("admin.adsDescription")}</p>
        </div>
        <FlushCountersButton />
      </div>

      <div className="flex flex-col gap-2">
        <div className="flex flex-col gap-1">
          <h3 className="font-heading text-sm font-medium">{t("admin.networkTitle")}</h3>
          <p className="text-sm text-muted-foreground">{t("admin.networkDescription")}</p>
          <p className="text-xs text-muted-foreground">{t("admin.networkReportingNote")}</p>
        </div>
        {placements.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("admin.campaignsEmpty")}</p>
        ) : (
          <SlotNetworkForm placements={placements} />
        )}
      </div>

      <div className="flex flex-col gap-2">
        <h3 className="font-heading text-sm font-medium">{t("admin.campaignsTitle")}</h3>
        {range ? <p className="text-xs text-muted-foreground tabular-nums">{range}</p> : null}
        {campaigns.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {pastLastPage ? t("pagination.pastLastPage") : t("admin.campaignsEmpty")}
          </p>
        ) : (
          <ul className="divide-y divide-border rounded-xl border border-border">
            {campaigns.map((campaign) => (
              <li
                key={campaign.id}
                className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
              >
                <span className="flex flex-wrap items-center gap-2 text-sm">
                  <span className="font-mono text-xs text-muted-foreground">#{campaign.id}</span>
                  <span className="font-medium">{campaign.title}</span>
                  <Badge variant={campaign.is_active ? "default" : "outline"}>
                    {campaign.is_active ? t("admin.active") : t("admin.campaignPausedLabel")}
                  </Badge>
                </span>
                <span className="flex items-center gap-3 text-xs text-muted-foreground">
                  <span>
                    {t("admin.impressions")}: {formatNumber(campaign.impressions_count)}
                  </span>
                  <span>
                    {t("admin.clicks")}: {formatNumber(campaign.clicks_count)}
                  </span>
                  <CampaignRowActions campaign={campaign} />
                </span>
              </li>
            ))}
          </ul>
        )}
        {campaignPage.total !== null && campaignPage.total > 0 ? (
          <Pager
            basePath="/admin/ads"
            query={{ placement_id: raw.placement_id }}
            skip={skip}
            limit={PAGE_SIZE}
            hasNext={skip + campaigns.length < campaignPage.total}
            total={campaignPage.total}
          />
        ) : null}
      </div>

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("admin.createCampaign")}</h3>
        {placements.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("admin.campaignsEmpty")}</p>
        ) : (
          <CampaignForm placements={placements} />
        )}
      </div>
    </section>
  );
}
