import { AuthModal } from "@/components/auth/auth-modal";
import { RegisterForm } from "@/components/auth/register-form";
import { safeNextPath } from "@/lib/auth/redirect";
import { t } from "@/lib/i18n";
import { firstValue, type RawSearchParams } from "@/lib/search-params";

type Props = { searchParams: Promise<RawSearchParams> };

/** The sign-up screen in a dialog, mirroring `app/register/page.tsx`. */
export default async function RegisterModalPage({ searchParams }: Props) {
  const params = await searchParams;

  return (
    <AuthModal title={t("auth.registerTitle")} description={t("auth.registerDescription")}>
      <RegisterForm next={safeNextPath(firstValue(params.next), "")} />
    </AuthModal>
  );
}
