import type { Metadata } from "next";

import { AuthShell } from "@/components/auth/auth-shell";
import { RegisterForm } from "@/components/auth/register-form";
import { safeNextPath } from "@/lib/auth/redirect";
import { t } from "@/lib/i18n";
import { firstValue, type RawSearchParams } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("auth.registerTitle"), t("auth.registerDescription"), "/register");
}

type Props = { searchParams: Promise<RawSearchParams> };

export default async function RegisterPage({ searchParams }: Props) {
  const params = await searchParams;

  return (
    <AuthShell title={t("auth.registerTitle")} description={t("auth.registerDescription")}>
      <RegisterForm next={safeNextPath(firstValue(params.next), "")} />
    </AuthShell>
  );
}
