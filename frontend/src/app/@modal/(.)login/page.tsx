import { AuthModal } from "@/components/auth/auth-modal";
import { LoginForm } from "@/components/auth/login-form";
import { safeNextPath } from "@/lib/auth/redirect";
import { t } from "@/lib/i18n";
import { firstValue, type RawSearchParams } from "@/lib/search-params";

type Props = { searchParams: Promise<RawSearchParams> };

/**
 * `/login` opened from inside the app: the same form as the page, in a dialog, with the URL
 * masked. A direct visit or a refresh renders `app/login/page.tsx` instead (ADR-022).
 */
export default async function LoginModalPage({ searchParams }: Props) {
  const params = await searchParams;

  return (
    <AuthModal title={t("auth.loginTitle")} description={t("auth.loginDescription")}>
      <LoginForm next={safeNextPath(firstValue(params.next), "")} />
    </AuthModal>
  );
}
