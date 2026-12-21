import { AuthModal } from "@/components/auth/auth-modal";
import { ForgotPasswordForm } from "@/components/auth/forgot-password-form";
import { safeNextPath } from "@/lib/auth/redirect";
import { t } from "@/lib/i18n";
import { firstValue, type RawSearchParams } from "@/lib/search-params";

type Props = { searchParams: Promise<RawSearchParams> };

/** The password reset screen in a dialog, mirroring `app/forgot-password/page.tsx`. */
export default async function ForgotPasswordModalPage({ searchParams }: Props) {
  const params = await searchParams;

  return (
    <AuthModal title={t("auth.forgotTitle")} description={t("auth.forgotDescription")}>
      <ForgotPasswordForm next={safeNextPath(firstValue(params.next), "")} />
    </AuthModal>
  );
}
