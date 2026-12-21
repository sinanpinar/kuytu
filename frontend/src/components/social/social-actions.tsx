"use client";

import { useMutation } from "@tanstack/react-query";
import { BookmarkIcon, HeartIcon, UserPlusIcon } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { toast } from "sonner";

import { Button, buttonVariants } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { ANONYMOUS_SOCIAL_STATE, type SocialState } from "@/lib/social-state";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Toggle = { active: boolean; count: number | null };

type Props = {
  /** Story to like/favorite; omitted on pages that only offer "follow" (author profile). */
  storyId?: number;
  authorId: number;
  /** `false` when the backend rejected the session — the island then invites a sign-in. */
  signedIn: boolean;
  /** Where an anonymous visitor goes to sign in, with `?next=` already encoded. */
  loginHref: string;
  /**
   * State rendered on the server (`GET …/social`). It seeds the island, so a reload keeps the
   * active buttons and the counters instead of resetting them to neutral (gap G-13).
   */
  initial?: SocialState;
  /**
   * The sentence under the anonymous buttons. The story page keeps the default; an author page
   * (no story on it) passes its own — "Sign in to react to this story" would be wrong there.
   */
  signInHint?: string;
};

function seed(initial: SocialState, key: "liked" | "favorited" | "followed"): Toggle {
  if (key === "liked") return { active: initial.liked, count: initial.likeCount };
  if (key === "favorited") return { active: initial.favorited, count: initial.favoriteCount };
  return { active: initial.followed, count: initial.followerCount };
}

function Count({ count }: { count: number | null }) {
  if (count === null) return null;
  return <span className="font-mono text-xs">{formatNumber(count)}</span>;
}

/**
 * Like / favorite / follow island.
 *
 * State and counts arrive from the read endpoint (`GET /stories/{id}/social`,
 * `GET /users/{id}/social`) and seed the component; after that the mutation response is the
 * only authority — the island is never optimistic about numbers.
 */
export function SocialActions({
  storyId,
  authorId,
  signedIn,
  loginHref,
  initial = ANONYMOUS_SOCIAL_STATE,
  signInHint,
}: Props) {
  const [like, setLike] = useState<Toggle>(() => seed(initial, "liked"));
  const [favorite, setFavorite] = useState<Toggle>(() => seed(initial, "favorited"));
  const [follow, setFollow] = useState<Toggle>(() => seed(initial, "followed"));

  const onError = () => {
    toast.error(t("story.social.failed"));
  };

  const likeMutation = useMutation({
    mutationFn: async () => {
      if (!storyId) return undefined;
      const { data } = await browserApi.POST("/api/v1/stories/{story_id}/like", {
        params: { path: { story_id: storyId } },
        headers: { "content-type": "application/json" },
      });
      return data;
    },
    onSuccess: (data) => setLike({ active: Boolean(data?.liked), count: data?.like_count ?? null }),
    onError,
  });

  const favoriteMutation = useMutation({
    mutationFn: async () => {
      if (!storyId) return undefined;
      const { data } = await browserApi.POST("/api/v1/stories/{story_id}/favorite", {
        params: { path: { story_id: storyId } },
        headers: { "content-type": "application/json" },
      });
      return data;
    },
    onSuccess: (data) =>
      setFavorite({ active: Boolean(data?.favorited), count: data?.favorite_count ?? null }),
    onError,
  });

  const followMutation = useMutation({
    mutationFn: async () => {
      const { data } = await browserApi.POST("/api/v1/users/{user_id}/follow", {
        params: { path: { user_id: authorId } },
        headers: { "content-type": "application/json" },
      });
      return data;
    },
    onSuccess: (data) =>
      setFollow({ active: Boolean(data?.followed), count: data?.follower_count ?? null }),
    onError,
  });

  if (!signedIn) {
    return (
      <div className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          {storyId ? (
            <>
              <Link
                href={loginHref}
                className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
              >
                <HeartIcon aria-hidden="true" className="size-4" />
                {t("story.social.like")}
                <Count count={like.count} />
              </Link>
              <Link
                href={loginHref}
                className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
              >
                <BookmarkIcon aria-hidden="true" className="size-4" />
                {t("story.social.favorite")}
                <Count count={favorite.count} />
              </Link>
            </>
          ) : null}
          <Link href={loginHref} className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
            <UserPlusIcon aria-hidden="true" className="size-4" />
            {t("story.social.follow")}
            <Count count={follow.count} />
          </Link>
        </div>
        <p className="text-xs text-muted-foreground">
          {signInHint ?? t("story.social.signInHint")}
        </p>
      </div>
    );
  }

  return (
    <div className="flex flex-wrap items-center gap-2">
      {storyId ? (
        <>
          <Button
            variant={like.active ? "default" : "outline"}
            size="sm"
            aria-pressed={like.active}
            disabled={likeMutation.isPending}
            onClick={() => likeMutation.mutate()}
          >
            <HeartIcon aria-hidden="true" className="size-4" />
            {like.active ? t("story.social.liked") : t("story.social.like")}
            <Count count={like.count} />
          </Button>

          <Button
            variant={favorite.active ? "default" : "outline"}
            size="sm"
            aria-pressed={favorite.active}
            disabled={favoriteMutation.isPending}
            onClick={() => favoriteMutation.mutate()}
          >
            <BookmarkIcon aria-hidden="true" className="size-4" />
            {favorite.active ? t("story.social.favorited") : t("story.social.favorite")}
            <Count count={favorite.count} />
          </Button>
        </>
      ) : null}

      <Button
        variant={follow.active ? "default" : "outline"}
        size="sm"
        aria-pressed={follow.active}
        disabled={followMutation.isPending}
        onClick={() => followMutation.mutate()}
      >
        <UserPlusIcon aria-hidden="true" className="size-4" />
        {follow.active ? t("story.social.following") : t("story.social.follow")}
        <Count count={follow.count} />
      </Button>
    </div>
  );
}
