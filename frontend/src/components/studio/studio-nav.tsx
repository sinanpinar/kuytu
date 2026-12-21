import { SectionNav, type SectionNavItem } from "@/components/admin/section-nav";
import { t } from "@/lib/i18n";

const studioNav: SectionNavItem[] = [
  { href: "/studio", label: t("studio.title"), match: ["/studio/story"] },
  { href: "/studio/ai-story", label: t("aiStory.title") },
  { href: "/studio/earnings", label: t("studio.earnings") },
];

/** Sub-navigation for the author studio. */
export function StudioNav() {
  return <SectionNav items={studioNav} label={t("studio.navigation")} />;
}
