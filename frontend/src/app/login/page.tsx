import type { Metadata } from "next";

import { AuthShell } from "@/components/auth/auth-shell";
import { LoginForm } from "@/components/auth/login-form";
import { safeNextPath } from "@/lib/auth/redirect";
import { t } from "@/lib/i18n";
import { firstValue, type RawSearchParams } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("auth.loginTitle"), t("auth.loginDescription"), "/login");
}

type Props = { searchParams: Promise<RawSearchParams> };

export default async function LoginPage({ searchParams }: Props) {
  const params = await searchParams;

  return (
    <AuthShell title={t("auth.loginTitle")} description={t("auth.loginDescription")}>
      <LoginForm next={safeNextPath(firstValue(params.next), "")} />
    </AuthShell>
  );
}
