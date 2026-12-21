import { notFound, permanentRedirect } from "next/navigation";

import { getStory } from "@/lib/api/catalog";
import { slugify, storyPath } from "@/lib/seo";

type Params = { storyId: string };
type Props = { params: Promise<Params> };

/**
 * Canonical URL short form: `/story/{id}` moves **permanently** to `/story/{id}/{slug}`.
 *
 * The id stays the lookup key (ADR-05) and the slug is the readable, keyword-bearing half, so
 * the pair is both rename-proof and indexable. Nothing renders here: a crawler or a shared
 * link that lost the slug gets one 308 to the canonical URL.
 */
export default async function StoryCanonicalRedirectPage({ params }: Props) {
  const { storyId } = await params;
  const id = Number.parseInt(storyId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  const story = await getStory(id);
  if (!story) notFound();

  permanentRedirect(storyPath(story.id, slugify(story.title)));
}
