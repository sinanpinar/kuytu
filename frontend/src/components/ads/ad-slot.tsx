import DOMPurify from "isomorphic-dompurify";

import { AdFrame } from "@/components/ads/ad-frame";
import { AdLink } from "@/components/ads/ad-link";
import { NetworkSlot } from "@/components/ads/network-slot";
import { getPlacement } from "@/lib/ads/placements";
import { getAd, getAdSlots } from "@/lib/api/catalog";
import { t } from "@/lib/i18n";

/**
 * One ad slot for one placement.
 *
 * The three states `getAd` can answer are handled separately, because two of them look alike and
 * must not behave alike (ADR-125):
 *
 * - **`suppressed`** (the API said `204`) renders **nothing at all**, and that includes the
 *   third-party network. `204` means "this viewer must not be advertised to": an active subscriber
 *   or `ADS_ENABLED` off. Handing that slot to a network would sell a paywall benefit back to the
 *   advertiser and could not be undone by the operator's kill switch.
 * - **`creative`** renders our own campaign — sold inventory is served first.
 * - **`none`** (a `200` with an empty list) offers the slot to the network. `NetworkSlot` answers
 *   `null` when that placement has no network configured, so an unconfigured deployment renders
 *   exactly nothing — the output this component had before any network existed.
 *
 * The creative is sanitized on the server and its attributes are stripped, so the only link is the
 * tracked one below (ADR-25); the frame keeps a fixed height so an ad never shifts the layout.
 * Not cached: `GET /ads` records an impression on every request.
 */
export async function AdSlot({
  placement,
  keywords,
  className,
}: {
  placement: string;
  /** The page's own tags (a story's tags plus its category). Never body text. */
  keywords?: readonly string[];
  className?: string;
}) {
  // `enabled: false` means this build does not serve the placement at all — a parked native slot, or
  // a name that only exists in a later deploy. Answering before the fetch keeps a parked slot from
  // recording an impression, and keeps an unknown name from asking the API for a 404.
  const declared = getPlacement(placement);
  if (!declared || !declared.enabled) return null;

  const [result, slots] = await Promise.all([getAd(placement), getAdSlots()]);
  if (result.kind === "suppressed") return null;
  if (result.kind === "none") {
    const slot = slots[placement];
    return slot ? (
      <NetworkSlot slot={slot} keywords={keywords ?? declared.keywords} className={className} />
    ) : null;
  }

  const ad = result.creative;
  const creative = DOMPurify.sanitize(ad.text_html, {
    ALLOWED_TAGS: ["p", "strong", "em", "br", "span", "ul", "li"],
    ALLOWED_ATTR: [],
  });

  const target = /^https?:\/\//i.test(ad.target_url) ? ad.target_url : null;

  return (
    <AdFrame
      placement={placement}
      className={["min-h-20 justify-center", className].filter(Boolean).join(" ")}
    >
      <div
        className="max-w-prose text-sm text-foreground [&_p]:m-0"
        // Sanitized above with an allow-list that removes every attribute.
        dangerouslySetInnerHTML={{ __html: creative }}
      />
      {target ? (
        <AdLink campaignId={ad.campaign_id} targetUrl={target} label={t("ads.cta")} />
      ) : null}
    </AdFrame>
  );
}
