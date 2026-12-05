import { Avatar, type MantineSize } from "@mantine/core";
import type { User } from "../types";

/** Gravatar picture when the user has an email, otherwise initials. */
export function UserAvatar({ user, size = "md" }: { user: Pick<User, "username" | "name" | "avatar_url">; size?: MantineSize | number }) {
  const label = user.name || user.username;
  const initials = label
    .split(/[\s._-]+/)
    .filter(Boolean)
    .map((p) => p[0])
    .join("")
    .slice(0, 2)
    .toUpperCase();
  return (
    <Avatar src={user.avatar_url} alt={label} size={size} radius="xl" color="blue">
      {initials}
    </Avatar>
  );
}
