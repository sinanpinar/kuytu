/** Role ordering shared by the server guards and the client menu. Pure, no cookies. */
export const ROLES = ["user", "author", "moderator", "admin"] as const;
export type Role = (typeof ROLES)[number];

export function isRoleAtLeast(role: string | null, required: Role): boolean {
  if (!role) return false;
  const actual = ROLES.indexOf(role as Role);
  const needed = ROLES.indexOf(required);
  return actual >= 0 && actual >= needed;
}
