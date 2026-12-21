"use client";

import { CoinsIcon, LockIcon } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { normalizeError } from "@/lib/errors";
import { t } from "@/lib/i18n";

type Props = {
  storyId: number;
  chapterId: number;
  price: number;
  balance: number | null;
  signedIn: boolean;
  loginHref: string;
};

/**
 * Paywall for a locked chapter. The balance and the result come from the server only; the
 * unlock is a single confirmed request and the page is re-rendered from its response.
 */
export function Paywall({ storyId, chapterId, price, balance, signedIn, loginHref }: Props) {
  const router = useRouter();
  const [pending, setPending] = useState(false);
  const [insufficient, setInsufficient] = useState(balance !== null && balance < price);

  async function unlock() {
    setPending(true);
    const { data, error, response } = await browserApi.POST(
      "/api/v1/stories/{story_id}/chapters/{chapter_id}/unlock",
      { params: { path: { story_id: storyId, chapter_id: chapterId } } },
    );

    if (data) {
      toast.success(t("reader.alreadyUnlocked"));
      router.refresh();
      setPending(false);
      return;
    }

    // The backend code decides the copy: a locked wallet is a local state, everything else is
    // reported as-is instead of being flattened into "something went wrong".
    const failure = normalizeError({
      status: response.status,
      body: error,
      headers: response.headers,
    });
    if (failure.code === "COIN_INSUFFICIENT") {
      setInsufficient(true);
    } else {
      toast.error(failure.message);
    }
    setPending(false);
  }

  return (
    <div className="mx-auto flex max-w-prose flex-col items-center gap-4 rounded-xl border border-border bg-card p-6 text-center">
      <LockIcon aria-hidden="true" className="size-6 text-muted-foreground" />
      <h2 className="font-serif text-xl">{t("reader.lockedTitle")}</h2>
      <p className="text-sm text-muted-foreground">{t("reader.lockedDescription")}</p>

      <dl className="flex items-center gap-6 text-sm">
        <div>
          <dt className="text-muted-foreground">{t("reader.price")}</dt>
          <dd className="font-mono">{price}</dd>
        </div>
        {signedIn ? (
          <div>
            <dt className="text-muted-foreground">{t("reader.balance")}</dt>
            <dd className="font-mono">{balance ?? "—"}</dd>
          </div>
        ) : null}
      </dl>

      {!signedIn ? (
        <Button render={<a href={loginHref} />}>{t("reader.signInToUnlock")}</Button>
      ) : insufficient ? (
        <div className="flex flex-col items-center gap-2">
          <p className="text-sm font-medium">{t("reader.insufficientTitle")}</p>
          <p className="text-xs text-muted-foreground">{t("reader.insufficientNote")}</p>
          <Button render={<a href="/wallet/buy-coins" />}>{t("money.buyCoins")}</Button>
        </div>
      ) : (
        <AlertDialog>
          <AlertDialogTrigger
            render={
              <Button>
                <CoinsIcon aria-hidden="true" className="size-4" />
                {t("reader.unlock")} · {price}
              </Button>
            }
          />
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>{t("reader.lockedTitle")}</AlertDialogTitle>
              <AlertDialogDescription>
                {t("reader.price")}: {price} · {t("reader.balance")}: {balance ?? "—"}
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
              <AlertDialogAction disabled={pending} onClick={() => void unlock()}>
                {pending ? t("reader.unlocking") : t("reader.unlock")}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      )}
    </div>
  );
}
