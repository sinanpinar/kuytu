"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";
import { ROLES, type Role } from "@/lib/roles";

type Props = {
  userId: number;
  role: string;
};

/**
 * Role assignment for one account (`PATCH /admin/users/{user_id}/role`).
 *
 * The API enforces the same rules the picker offers: an admin can move users, authors and
 * moderators, never another admin, and never their own role.
 */
export function RoleForm({ userId, role }: Props) {
  const router = useRouter();
  const [selected, setSelected] = useState<string>(role);
  const [pending, setPending] = useState(false);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (selected === role) return;

    setPending(true);
    const { error, response } = await browserApi.PATCH("/api/v1/admin/users/{user_id}/role", {
      params: { path: { user_id: userId } },
      body: { role: selected as Role },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.roleChanged"));
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <div className="flex flex-col gap-1.5">
        <label htmlFor="user-role" className="text-sm font-medium">
          {t("admin.roleLabel")}
        </label>
        <SelectField
          id="user-role"
          className="h-9 rounded-lg px-2"
          value={selected}
          onChange={setSelected}
          options={ROLES.map((option) => ({ value: option, label: option }))}
        />
      </div>
      <Button type="submit" size="sm" disabled={pending || selected === role}>
        {t("admin.updateRole")}
      </Button>
    </form>
  );
}
