"use client";

import { browserApi } from "@/lib/api/client";

type Props = {
  campaignId: number;
  targetUrl: string;
  label: string;
};

/**
 * The only clickable element of an ad slot. The click is recorded through the proxy without
 * blocking navigation; the destination opens in a new tab with `sponsored` semantics.
 */
export function AdLink({ campaignId, targetUrl, label }: Props) {
  return (
    <a
      href={targetUrl}
      target="_blank"
      rel="sponsored noopener noreferrer"
      className="text-sm font-medium text-primary underline underline-offset-4 hover:text-primary/80"
      onClick={() => {
        // The tunnel rejects mutating calls without a JSON content type; the endpoint takes no body.
        void browserApi.POST("/api/v1/ads/{campaign_id}/click", {
          params: { path: { campaign_id: campaignId } },
          headers: { "content-type": "application/json" },
        });
      }}
    >
      {label}
    </a>
  );
}
