import { NotFoundBody } from "@/components/layout/not-found-body";

/**
 * A missing resource *inside* the site: the header and footer stay (the reader is still browsing),
 * only the middle changes. `notFound()` from a page in `(site)` lands here.
 */
export default function SiteNotFound() {
  return <NotFoundBody />;
}
