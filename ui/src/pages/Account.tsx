import { startRegistration } from "@simplewebauthn/browser";
import { Alert, Badge, Button, Card, Divider, Group, SimpleGrid, Stack, Table, Text, TextInput, Title } from "@mantine/core";
import { IconFingerprint, IconTrash } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, get, patch, post } from "../api";
import { useAuth } from "../auth";
import { PasswordForm } from "../components/PasswordForm";
import { PageHeader } from "../components/ui";
import { UserAvatar } from "../components/UserAvatar";
import type { PasskeyInfo, User } from "../types";
import { describeScope, errMsg, fmtTime, notifyError, notifyOk } from "../util";

function ProfileForm({ user }: { user: User }) {
  const { refresh } = useAuth();
  const [name, setName] = useState(user.name ?? "");
  const [email, setEmail] = useState(user.email ?? "");
  const p = user.permissions;
  const m = useMutation({
    mutationFn: () => patch<User>("/v1/me/profile", { name, email }),
    onSuccess: () => {
      notifyOk("Profile saved");
      void refresh();
    },
    onError: (e) => notifyError(e, "Could not save profile"),
  });
  return (
    <Card padding="lg">
      <Group gap="md" wrap="nowrap" mb="lg">
        <UserAvatar user={user} size={64} />
        <div style={{ minWidth: 0 }}>
          <Group gap="xs" align="center">
            <Title order={3}>{user.name || user.username}</Title>
            <Badge variant="light">{user.role.replace("_", " ")}</Badge>
          </Group>
          <Text size="sm" c="dimmed">
            @{user.username}
          </Text>
        </div>
      </Group>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          m.mutate();
        }}
      >
        <Stack gap="md">
          <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
            <TextInput label="Name" placeholder="Your name" value={name} onChange={(e) => setName(e.currentTarget.value)} />
            <TextInput label="Email" placeholder="you@example.com" value={email} onChange={(e) => setEmail(e.currentTarget.value)} />
          </SimpleGrid>
          <Text size="xs" c="dimmed">
            Your email is unique, and you can sign in with it.{" "}
            {user.email ? "Your picture comes from Gravatar, matched to this email." : "Add one to show a Gravatar picture."}
          </Text>
          <Group justify="flex-end">
            <Button type="submit" loading={m.isPending} disabled={name === (user.name ?? "") && email === (user.email ?? "")}>
              Save profile
            </Button>
          </Group>
        </Stack>
      </form>
      <Divider my="lg" label="Your access" labelPosition="left" />
      <Group gap="xs">
        <Badge variant="outline" color="gray" tt="none">
          namespaces: {describeScope(p.namespaces)}
        </Badge>
        <Badge variant="outline" color="gray" tt="none">
          environments: {describeScope(p.environments)}
        </Badge>
        <Badge variant="outline" color={p.write ? "blue" : "gray"} tt="none">
          {p.write ? "can edit flags" : "read only"}
        </Badge>
        {p.approval_envs.length > 0 && (
          <Badge variant="outline" color="yellow" tt="none">
            approval needed for {describeScope(p.approval_envs)}
          </Badge>
        )}
        {p.add_users && (
          <Badge variant="outline" color="gray" tt="none">
            can add users
          </Badge>
        )}
        {p.delete_users && (
          <Badge variant="outline" color="gray" tt="none">
            can delete users
          </Badge>
        )}
      </Group>
    </Card>
  );
}

function Passkeys() {
  const { refresh } = useAuth();
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const q = useQuery({ queryKey: ["passkeys"], queryFn: () => get<PasskeyInfo[]>("/v1/me/passkeys") });
  const done = () => {
    void qc.invalidateQueries({ queryKey: ["passkeys"] });
    void refresh();
  };
  const add = useMutation({
    mutationFn: async () => {
      const { challenge_id, options } = await post<{ challenge_id: string; options: { publicKey: any } }>("/v1/me/passkeys/register/start");
      const credential = await startRegistration({ optionsJSON: options.publicKey });
      await post("/v1/me/passkeys/register/finish", { challenge_id, name: name || undefined, credential });
    },
    onSuccess: () => {
      notifyOk("Passkey added");
      setName("");
      done();
    },
    onError: (e) => notifyError(/NotAllowed|InvalidState/i.test(`${(e as Error).name}`) ? new Error("Passkey registration was cancelled, or this device already has one registered.") : new Error(errMsg(e)), "Could not add passkey"),
  });
  const remove = useMutation({
    mutationFn: (id: string) => del(`/v1/me/passkeys/${id}`),
    onSuccess: done,
    onError: (e) => notifyError(e, "Could not remove passkey"),
  });
  return (
    <Card padding="lg">
      <Title order={4}>Passkeys</Title>
      <Text size="sm" c="dimmed" mb="md">
        Sign in with your device (fingerprint, face, security key) instead of a password. You can register several.
      </Text>
      <Table verticalSpacing="xs" mb="md" style={{ tableLayout: "auto" }}>
        <Table.Tbody>
          {(q.data ?? []).map((k) => (
            <Table.Tr key={k.id}>
              <Table.Td fw={500} style={{ verticalAlign: "middle" }}>{k.name}</Table.Td>
              <Table.Td>
                <Text size="xs" c="dimmed">
                  added {fmtTime(k.created_at)}
                  {k.last_used_at && ` · last used ${fmtTime(k.last_used_at)}`}
                </Text>
              </Table.Td>
              <Table.Td ta="right">
                <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={remove.isPending && remove.variables === k.id} onClick={() => window.confirm(`Remove passkey “${k.name}”?`) && remove.mutate(k.id)}>
                  Remove
                </Button>
              </Table.Td>
            </Table.Tr>
          ))}
          {q.data?.length === 0 && (
            <Table.Tr>
              <Table.Td>
                <Text size="sm" c="dimmed">
                  No passkeys yet.
                </Text>
              </Table.Td>
            </Table.Tr>
          )}
        </Table.Tbody>
      </Table>
      <Group align="flex-end" wrap="wrap">
        <TextInput label="Name" placeholder="e.g. MacBook Touch ID" style={{ flex: 1, minWidth: 200 }} value={name} onChange={(e) => setName(e.currentTarget.value)} />
        <Button leftSection={<IconFingerprint size={16} />} loading={add.isPending} onClick={() => add.mutate()}>
          Add a passkey
        </Button>
      </Group>
    </Card>
  );
}

export default function Account() {
  const { user, refresh } = useAuth();
  const u = user!;
  const dropPassword = useMutation({
    mutationFn: () => del("/v1/me/password"),
    onSuccess: () => {
      notifyOk("You now sign in with passkeys only.");
      void refresh();
    },
    onError: (e) => notifyError(e),
  });
  return (
    <Stack maw={760} gap="lg">
      <PageHeader title="Your account" description="Your profile, sign-in methods and what you can access." />
      <ProfileForm user={u} />
      <Card padding="lg">
        <Title order={4} mb="sm">
          {u.has_password ? "Password" : "Set a password"}
        </Title>
        <PasswordForm hasPassword={u.has_password} onDone={() => void refresh()} />
        {u.has_password && (u.passkeys ?? 0) > 0 && (
          <Alert mt="md" color="gray" title="Passkey-only sign-in">
            <Text size="sm" mb="xs">
              You have a passkey, so you can remove the password entirely. If you lose every passkey you will be locked out until an admin recreates your account.
            </Text>
            <Button size="xs" color="red" variant="light" loading={dropPassword.isPending} onClick={() => window.confirm("Remove your password and sign in with passkeys only?") && dropPassword.mutate()}>
              Remove password
            </Button>
          </Alert>
        )}
      </Card>

      <Passkeys />
    </Stack>
  );
}
