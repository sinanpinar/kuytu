import Link from "next/link";

import { buttonVariants } from "@/components/ui/button";
import { t } from "@/lib/i18n";

/**
 * The body of a 404.
 *
 * Two files render it: `app/not-found.tsx` (an URL that matched no route at all — there is no site
 * chrome there) and `app/(site)/not-found.tsx` (something inside the site was missing, so the
 * header and footer stay and only the middle changes).
 */
export function NotFoundBody() {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-col items-start gap-(--density-stack) px-4 py-24 sm:px-6">
      <p className="text-sm font-medium text-primary">404</p>
      <h1 className="font-heading text-2xl font-semibold tracking-tight">{t("notFound.title")}</h1>
      <p className="text-muted-foreground">{t("notFound.description")}</p>
      <Link href="/" className={buttonVariants()}>
        {t("notFound.action")}
      </Link>
    </div>
  );
}
