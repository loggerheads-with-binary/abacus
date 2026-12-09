import { Badge, Button, Card, Group, Modal, PasswordInput, SegmentedControl, Select, Skeleton, Stack, Switch, Table, TagsInput, Text, TextInput, Title, Tooltip } from "@mantine/core";
import { useDebouncedValue, useDisclosure } from "@mantine/hooks";
import { IconPencil, IconPlus, IconSearch, IconTrash, IconWand } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, patch, post } from "../api";
import { useAuth } from "../auth";
import { useEnvironments, useNamespaces, usePaged } from "../hooks";
import { Pager } from "../components/kit/Pager";
import { EmptyState } from "../components/ui";
import type { Perms, User } from "../types";
import { describeScope, fmtTime, notifyError, notifyOk, randomPassword } from "../util";
import { UserAvatar } from "../components/UserAvatar";

type PermForm = { namespaces: string[]; environments: string[]; edit_namespaces: string[] | undefined; edit_environments: string[] | undefined; write: boolean; approval_envs: string[]; add_users: boolean; delete_users: boolean; approve: boolean; version_envs: string[] };

/** The permission inputs shared by creating and editing a user. */
function PermissionFields<T extends PermForm>({ f, set, mp, namespaces, environments, approveLocked }: { f: T; set: <K extends keyof T>(k: K, v: T[K]) => void; mp: Perms; namespaces: string[]; environments: string[]; approveLocked?: boolean }) {
  return (
    <>
      <Text size="xs" c="dimmed">
        You can only grant what you hold yourself: namespaces {describeScope(mp.namespaces)}, environments {describeScope(mp.environments)}
        {mp.write ? ", editing" : ", read only"}.
        {mp.approval_envs.length > 0 && ` Your approval requirement (${mp.approval_envs.join(", ")}) is inherited automatically.`}
      </Text>
      <TagsInput label="Namespaces" description="Names, or * for all." placeholder="Pick or type, then Enter" data={["*", ...namespaces]} value={f.namespaces} onChange={(v) => set("namespaces", v)} />
      <TagsInput label="Environments" placeholder="Pick or type, then Enter" data={["*", ...environments]} value={f.environments} onChange={(v) => set("environments", v)} />
      <TagsInput label="Can edit in namespaces" description="Read scope above is the default. Narrow it to allow editing only some." placeholder="Same as read scope" data={["*", ...namespaces]} value={f.edit_namespaces ?? f.namespaces} onChange={(v) => set("edit_namespaces", v)} />
      <TagsInput label="Can edit in environments" description="Read scope above is the default. Needs 'Can edit flags'." placeholder="Same as read scope" data={["*", ...environments]} value={f.edit_environments ?? f.environments} onChange={(v) => set("edit_environments", v)} />
      <TagsInput
        label="Needs approval for"
        description="Promotions into these environments wait for another user's approval, and direct edits there are blocked."
        placeholder="None"
        data={environments}
        value={Array.from(new Set([...f.approval_envs, ...mp.approval_envs]))}
        onChange={(v) => set("approval_envs", v)}
      />
      <TagsInput label="Version Management in environments" description="May roll an environment back to an earlier saved version. Only where listed." placeholder="None" data={["*", ...environments]} value={f.version_envs} onChange={(v) => set("version_envs", v)} />
      <Group>
        <Switch label="Can edit flags" checked={f.write} disabled={!mp.write} onChange={(e) => set("write", e.currentTarget.checked)} />
        <Switch label="Can add users" checked={f.add_users} disabled={!mp.add_users} onChange={(e) => set("add_users", e.currentTarget.checked)} />
        <Switch label="Can delete users" checked={f.delete_users} disabled={!mp.delete_users} onChange={(e) => set("delete_users", e.currentTarget.checked)} />
        <Switch label="Can approve" checked={f.approve} disabled={!mp.approve || approveLocked} onChange={(e) => set("approve", e.currentTarget.checked)} />
      </Group>
    </>
  );
}

function AddUserModal({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  const { isAdmin, user: me } = useAuth();
  const qc = useQueryClient();
  const ns = useNamespaces();
  const envs = useEnvironments();
  const [f, setF] = useState({
    username: "",
    name: "",
    email: "",
    password: "",
    role: "user",
    namespaces: [] as string[],
    environments: [] as string[],
    edit_namespaces: undefined as string[] | undefined,
    edit_environments: undefined as string[] | undefined,
    write: false,
    approval_envs: [] as string[],
    add_users: false,
    delete_users: false,
    approve: false,
    version_envs: [] as string[],
  });
  const set = <K extends keyof typeof f>(k: K, v: (typeof f)[K]) => setF({ ...f, [k]: v });
  const mp = me!.permissions;
  const m = useMutation({
    mutationFn: () => post("/v1/users", f),
    onSuccess: () => {
      notifyOk(`${f.username} must change this temporary password on first sign-in.`, "User created");
      void qc.invalidateQueries({ queryKey: ["users"] });
      onClose();
    },
    onError: (e) => notifyError(e, "Could not create user"),
  });
  return (
    <Modal opened={opened} onClose={onClose} title="Add user" size="lg">
      <Stack>
        <Group grow align="flex-start">
          <TextInput label="Username" description="a-z 0-9 - _ ." placeholder="jane.doe" value={f.username} onChange={(e) => set("username", e.currentTarget.value)} data-autofocus />
          <TextInput label="Name" description="Optional, shown instead of the username." placeholder="Jane Doe" value={f.name} onChange={(e) => set("name", e.currentTarget.value)} />
        </Group>
        <Group grow align="flex-start">
          <TextInput label="Email" description="Optional. Unique. They can sign in with it too." placeholder="jane@example.com" value={f.email} onChange={(e) => set("email", e.currentTarget.value)} />
          <PasswordInput
            label="Temporary password"
            description="8+ characters. They must change it at first sign-in."
            placeholder="Generate or type one"
            value={f.password}
            onChange={(e) => set("password", e.currentTarget.value)}
            rightSection={
              <Tooltip label="Generate">
                <IconWand size={16} style={{ cursor: "pointer" }} onClick={() => set("password", randomPassword())} />
              </Tooltip>
            }
          />
        </Group>
        <Select
          label="Role"
          allowDeselect={false}
          data={[{ value: "user", label: "User: only the permissions below" }, ...(isAdmin ? [{ value: "admin", label: "Admin: everything" }] : [])]}
          value={f.role}
          onChange={(v) => v && set("role", v)}
        />
        {f.role === "user" && (
          <>
            <PermissionFields f={f} set={set} mp={mp} namespaces={ns.data ?? []} environments={envs.data ?? []} />
          </>
        )}
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>
            Cancel
          </Button>
          <Button loading={m.isPending} disabled={!f.username || f.password.length < 8} onClick={() => m.mutate()}>
            Create user
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

/** Changes what an existing user may do from their next request on. Their sessions and API keys are left as they are. */
function EditPermissionsModal({ user, onClose }: { user: User; onClose: () => void }) {
  const { isAdmin, user: me } = useAuth();
  const qc = useQueryClient();
  const ns = useNamespaces();
  const envs = useEnvironments();
  const p = user.permissions;
  const same = (a: string[], b: string[]) => a.join("\n") === b.join("\n");
  const [f, setF] = useState<PermForm>({
    namespaces: p.namespaces,
    environments: p.environments,
    edit_namespaces: same(p.edit_namespaces, p.namespaces) ? undefined : p.edit_namespaces,
    edit_environments: same(p.edit_environments, p.environments) ? undefined : p.edit_environments,
    write: p.write,
    approval_envs: p.approval_envs,
    add_users: p.add_users,
    delete_users: p.delete_users,
    approve: p.approve,
    version_envs: p.version_envs ?? [],
  });
  const set = <K extends keyof PermForm>(k: K, v: PermForm[K]) => setF({ ...f, [k]: v });
  const m = useMutation({
    mutationFn: () =>
      patch(`/v1/users/${user.username}`, {
        namespaces: f.namespaces,
        environments: f.environments,
        edit_namespaces: f.edit_namespaces ?? f.namespaces,
        edit_environments: f.edit_environments ?? f.environments,
        write: f.write,
        approval_envs: f.approval_envs,
        version_envs: f.version_envs,
        add_users: f.add_users,
        delete_users: f.delete_users,
        // the approve switch is the admins' own
        ...(isAdmin && f.approve !== p.approve ? { approve: f.approve } : {}),
      }),
    onSuccess: () => {
      notifyOk(`${user.username}'s new permissions apply from their next request.`, "Permissions updated");
      void qc.invalidateQueries({ queryKey: ["users"] });
      onClose();
    },
    onError: (e) => notifyError(e, "Could not update permissions"),
  });
  return (
    <Modal opened onClose={onClose} title={`Permissions for ${user.name || user.username}`} size="lg">
      <Stack>
        <PermissionFields f={f} set={set} mp={me!.permissions} namespaces={ns.data ?? []} environments={envs.data ?? []} approveLocked={!isAdmin} />
        <Text size="xs" c="dimmed">
          Takes effect from their next request. Sessions stay signed in, and API keys they already made keep the scope they were created with.
        </Text>
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>
            Cancel
          </Button>
          <Button loading={m.isPending} disabled={!f.namespaces.length && !f.environments.length} onClick={() => m.mutate()}>
            Save permissions
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

export default function Users() {
  const { user: me, isAdmin } = useAuth();
  const qc = useQueryClient();
  const [adding, a] = useDisclosure();
  const [editing, setEditing] = useState<User | null>(null);
  const [search, setSearch] = useState("");
  const [term] = useDebouncedValue(search.trim(), 300);
  const [role, setRole] = useState("all");
  const [sort, setSort] = useState("username");
  const [perPage, setPerPage] = useState(25);
  // searching, role filter, sorting and paging are done by the server
  const q = usePaged<User>("users", "/v1/users", { q: term, role: role === "all" ? undefined : role, sort }, { perPage });
  const remove = useMutation({
    mutationFn: (name: string) => del(`/v1/users/${name}`),
    onSuccess: (_, name) => {
      notifyOk(`${name} deleted; their sessions and API keys are revoked.`);
      void qc.invalidateQueries({ queryKey: ["users"] });
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });
  const setApprove = useMutation({
    mutationFn: (v: { name: string; approve: boolean }) => patch(`/v1/users/${v.name}`, { approve: v.approve }),
    onSuccess: (_, v) => {
      notifyOk(`${v.name} ${v.approve ? "can now approve" : "can no longer approve"}.`);
      void qc.invalidateQueries({ queryKey: ["users"] });
    },
    onError: (e) => notifyError(e, "Could not change approve access"),
  });
  const mp = me!.permissions;
  return (
    <Stack>
      <Group justify="space-between">
        <div>
          <Title order={2}>Users</Title>
          <Text size="sm" c="dimmed">
            You can add, edit and delete users whose permissions are no greater than yours.
          </Text>
        </div>
        <Button leftSection={<IconPlus size={16} />} disabled={!(isAdmin || mp.add_users)} onClick={a.open}>
          Add user
        </Button>
      </Group>
      <Group justify="space-between" gap="sm">
        <Group gap="sm">
          <TextInput w={{ base: "100%", sm: 300 }} placeholder="Search by username, name or email…" aria-label="Search users" leftSection={<IconSearch size={16} />} value={search} onChange={(e) => setSearch(e.currentTarget.value)} />
          <SegmentedControl
            aria-label="Role"
            value={role}
            onChange={setRole}
            data={[
              { value: "all", label: "All" },
              { value: "user", label: "Users" },
              { value: "admin", label: "Admins" },
              { value: "super_admin", label: "Super admins" },
            ]}
          />
        </Group>
        <Select
          w={200}
          aria-label="Sort by"
          allowDeselect={false}
          data={[
            { value: "username", label: "Username A–Z" },
            { value: "-username", label: "Username Z–A" },
            { value: "-created", label: "Newest first" },
            { value: "created", label: "Oldest first" },
            { value: "-last_login", label: "Last sign-in, recent" },
            { value: "last_login", label: "Last sign-in, oldest" },
          ]}
          value={sort}
          onChange={(v) => v && setSort(v)}
        />
      </Group>
      <Card p={0} style={{ overflowX: "auto" }}>
      <Table highlightOnHover verticalSpacing="sm">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>User</Table.Th>
            <Table.Th>Role</Table.Th>
            <Table.Th>Namespaces</Table.Th>
            <Table.Th>Environments</Table.Th>
            <Table.Th>Can</Table.Th>
            <Table.Th>Sign-in</Table.Th>
            <Table.Th>Created</Table.Th>
            <Table.Th>Last login</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {(q.data?.items ?? []).map((u) => {
            const p = u.permissions;
            const editable = (isAdmin || mp.add_users) && u.id !== me!.id && u.role === "user";
            const deletable = (isAdmin || mp.delete_users) && u.id !== me!.id && u.role !== "super_admin";
            return (
              <Table.Tr key={u.id}>
                <Table.Td>
                  <Group gap="sm" wrap="nowrap">
                    <UserAvatar user={u} size="sm" />
                    <div>
                      <Text fw={600} size="sm">
                        {u.name || u.username}
                        {u.id === me!.id && (
                          <Text span size="xs" c="dimmed">
                            {" "}
                            (you)
                          </Text>
                        )}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {u.name ? `${u.username} · ` : ""}
                        {u.email ?? "no email"}
                      </Text>
                    </div>
                  </Group>
                </Table.Td>
                <Table.Td>
                  <Badge variant="light" color={u.role === "user" ? "gray" : "violet"}>
                    {u.role.replace("_", " ")}
                  </Badge>
                </Table.Td>
                <Table.Td>{describeScope(p.namespaces)}</Table.Td>
                <Table.Td>
                  {describeScope(p.environments)}
                  {p.version_envs?.length > 0 && u.role === "user" && (
                    <Text size="xs" c="dimmed">
                      versions: {describeScope(p.version_envs)}
                    </Text>
                  )}
                  {p.approval_envs.length > 0 && (
                    <Text size="xs" c="yellow.8">
                      approval: {describeScope(p.approval_envs)}
                    </Text>
                  )}
                </Table.Td>
                <Table.Td>
                  <Group gap={4}>
                    <Badge size="xs" variant="outline" color={p.write ? "blue" : "gray"}>
                      {p.write ? "edit" : "read"}
                    </Badge>
                    {p.add_users && (
                      <Badge size="xs" variant="outline">
                        add users
                      </Badge>
                    )}
                    {p.delete_users && (
                      <Badge size="xs" variant="outline">
                        delete users
                      </Badge>
                    )}
                    {isAdmin ? (
                      <Switch size="xs" label="approve" checked={p.approve} disabled={setApprove.isPending} onChange={(e) => setApprove.mutate({ name: u.username, approve: e.currentTarget.checked })} />
                    ) : (
                      p.approve && (
                        <Badge size="xs" variant="outline">
                          approve
                        </Badge>
                      )
                    )}
                  </Group>
                </Table.Td>
                <Table.Td>
                  <Text size="xs">
                    {u.has_password ? "password" : "passkey only"}
                    {u.must_change_password && " · must change"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {fmtTime(u.created_at)}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Text size="xs" c="dimmed">
                    {fmtTime(u.last_login_at) || "never"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  {editable && (
                    <Button size="compact-xs" variant="subtle" leftSection={<IconPencil size={14} />} onClick={() => setEditing(u)}>
                      Permissions
                    </Button>
                  )}
                  {deletable && (
                    <Button
                      size="compact-xs"
                      variant="subtle"
                      color="red"
                      leftSection={<IconTrash size={14} />}
                      loading={remove.isPending && remove.variables === u.username}
                      onClick={() => window.confirm(`Delete ${u.username}? Their sessions and API keys stop working immediately.`) && remove.mutate(u.username)}
                    >
                      Delete
                    </Button>
                  )}
                </Table.Td>
              </Table.Tr>
            );
          })}
        </Table.Tbody>
      </Table>
      {q.isLoading && (
        <Stack p="md" gap="sm">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} h={34} />
          ))}
        </Stack>
      )}
      {q.data?.total === 0 && <EmptyState icon={IconSearch} title="No users match" text="Try a different search or role." />}
      </Card>
      <Pager data={q.data} page={q.page} onPage={q.setPage} perPage={perPage} onPerPage={setPerPage} noun="users" />
      {a && <AddUserModal opened={adding} onClose={a.close} />}
      {editing && <EditPermissionsModal key={editing.id} user={editing} onClose={() => setEditing(null)} />}
    </Stack>
  );
}
