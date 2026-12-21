import type { Metadata } from "next";

import { AuthShell } from "@/components/auth/auth-shell";
import { ForgotPasswordForm } from "@/components/auth/forgot-password-form";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("auth.forgotTitle"), t("auth.forgotDescription"), "/forgot-password");
}

export default function ForgotPasswordPage() {
  return (
    <AuthShell title={t("auth.forgotTitle")} description={t("auth.forgotDescription")}>
      <ForgotPasswordForm />
    </AuthShell>
  );
}
