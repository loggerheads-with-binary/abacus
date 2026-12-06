import { Button, PasswordInput, Stack } from "@mantine/core";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { post } from "../api";
import { notifyError, notifyOk } from "../util";

/** Change password. `hasPassword` false = passkey-only account setting its first password. */
export function PasswordForm({ hasPassword, onDone }: { hasPassword: boolean; onDone?: () => void }) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const m = useMutation({
    mutationFn: () => post("/v1/me/password", { current_password: hasPassword ? current : undefined, new_password: next }),
    onSuccess: () => {
      notifyOk("Password changed");
      setCurrent("");
      setNext("");
      setConfirm("");
      onDone?.();
    },
    onError: (e) => notifyError(e, "Could not change password"),
  });
  const ready = next.length >= 8 && next === confirm && (!hasPassword || current.length > 0);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) m.mutate();
      }}
    >
      <Stack gap="sm">
        {hasPassword && <PasswordInput label="Current password" placeholder="Your current password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.currentTarget.value)} />}
        <PasswordInput label="New password" description="At least 8 characters." placeholder="Choose a new password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.currentTarget.value)} />
        <PasswordInput
          label="Confirm new password"
          placeholder="Repeat the new password"
          autoComplete="new-password"
          value={confirm}
          error={confirm && next !== confirm ? "Passwords do not match" : undefined}
          onChange={(e) => setConfirm(e.currentTarget.value)}
        />
        <Button type="submit" loading={m.isPending} disabled={!ready}>
          Change password
        </Button>
      </Stack>
    </form>
  );
}
