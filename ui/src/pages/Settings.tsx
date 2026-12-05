import { ActionIcon, Badge, Button, Card, ColorInput, Group, NumberInput, SimpleGrid, Stack, Switch, TagsInput, Text, TextInput, Title, Tooltip } from "@mantine/core";
import { IconArrowDown, IconArrowRight, IconArrowUp, IconShieldCheck } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Fragment, useState } from "react";
import { get, post, put } from "../api";
import { useAuth } from "../auth";
import { PageHeader, TagBadge, autoEnvColor, cssColor } from "../components/ui";
import { useEnvDetails, useNamespaces, useTags } from "../hooks";
import type { EnvInfo, Tag, User } from "../types";
import { notifyError, notifyOk } from "../util";

const swatches = ["#12b886", "#228be6", "#7950f2", "#f08c00", "#e64980", "#15aabf", "#82c91e", "#e03131", "#868e96"];

function Namespaces() {
  const { isAdmin } = useAuth();
  const qc = useQueryClient();
  const ns = useNamespaces();
  const [name, setName] = useState("");
  const m = useMutation({
    mutationFn: () => post("/v1/namespaces", { name }),
    onSuccess: () => {
      notifyOk(`Created ${name}`);
      setName("");
      void qc.invalidateQueries({ queryKey: ["namespaces"] });
    },
    onError: (e) => notifyError(e, "Could not create"),
  });
  return (
    <Card padding="lg">
      <Title order={4}>Namespaces</Title>
      <Text size="sm" c="dimmed" mb="md">
        Group flags by team or product. “default” always exists.
      </Text>
      <Group gap="xs" mb="md">
        {(ns.data ?? []).map((n) => (
          <Badge key={n} size="lg" variant="light" tt="none">
            {n}
          </Badge>
        ))}
      </Group>
      {isAdmin && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name) m.mutate();
          }}
        >
          <Group align="flex-end">
            <TextInput label="New namespace" placeholder="a-z 0-9 - _ ." value={name} onChange={(e) => setName(e.currentTarget.value)} />
            <Button type="submit" loading={m.isPending} disabled={!name}>
              Create
            </Button>
          </Group>
        </form>
      )}
    </Card>
  );
}

/** The promotion flow at a glance: coloured stages joined by arrows, with a shield where approval is required. */
function PipelineStrip({ envs }: { envs: EnvInfo[] }) {
  return (
    <Group gap="xs" wrap="wrap">
      {envs.map((e, i) => (
        <Fragment key={e.name}>
          {i > 0 && <IconArrowRight size={18} opacity={0.4} />}
          <Badge size="xl" variant="light" tt="none" color={e.color || autoEnvColor(e.name)} leftSection={<span style={{ width: 9, height: 9, borderRadius: "50%", background: cssColor(e.color || autoEnvColor(e.name)), display: "block" }} />}
            rightSection={e.required_approvals > 0 ? <Tooltip label={`${e.required_approvals} approval${e.required_approvals > 1 ? "s" : ""} required`}><IconShieldCheck size={14} /></Tooltip> : undefined}>
            {e.name}
          </Badge>
        </Fragment>
      ))}
    </Group>
  );
}

/** Usernames that can be named as approvers; only admins edit the list, and only they can list users. */
function useApproverCandidates(enabled: boolean) {
  const q = useQuery({ queryKey: ["users"], queryFn: () => get<User[]>("/v1/users"), enabled });
  return (q.data ?? []).filter((u) => u.permissions.approve).map((u) => u.username);
}

function EnvRow({ env, others, index, count, canEdit, move, busy }: { env: EnvInfo; others: string[]; index: number; count: number; canEdit: boolean; move: (dir: -1 | 1) => void; busy: boolean }) {
  const qc = useQueryClient();
  const [color, setColor] = useState(env.color ?? "");
  const [req, setReq] = useState<number>(env.required_approvals);
  const [approvers, setApprovers] = useState<string[]>(env.approvers);
  const [direct, setDirect] = useState(env.direct_writes);
  const [promotesTo, setPromotesTo] = useState(env.promotes_to);
  const [copyFrom, setCopyFrom] = useState(env.copy_from);
  const candidates = useApproverCandidates(canEdit);
  const dirty = color !== (env.color ?? "") || req !== env.required_approvals || approvers.join() !== env.approvers.join() || direct !== env.direct_writes || promotesTo.join() !== env.promotes_to.join() || copyFrom.join() !== env.copy_from.join();
  const save = useMutation({
    mutationFn: () => put(`/v1/environments/${env.name}`, { color, required_approvals: req, approvers, direct_writes: direct, promotes_to: promotesTo, copy_from: copyFrom }),
    onSuccess: () => {
      notifyOk(`Saved ${env.name}`);
      void qc.invalidateQueries({ queryKey: ["env-details"] });
    },
    onError: (e) => notifyError(e, "Could not save"),
  });
  const shown = color || autoEnvColor(env.name);
  return (
    <Card padding="md">
      <Group justify="space-between" wrap="wrap" gap="md">
        <Group gap="md" wrap="nowrap" miw={160}>
          <Text c="dimmed" fw={700} w={18} ta="center">
            {index + 1}
          </Text>
          <span style={{ width: 12, height: 12, borderRadius: "50%", background: cssColor(shown), flex: "none" }} />
          <Text fw={700}>{env.name}</Text>
        </Group>
        <Group gap="md" align="flex-end" wrap="wrap">
          <ColorInput
            label="Colour"
            w={170}
            disabled={!canEdit}
            format="hex"
            swatches={swatches}
            placeholder="Automatic"
            value={color}
            onChange={setColor}
            rightSection={color && canEdit ? <ActionIcon size="xs" variant="subtle" color="gray" aria-label="Use automatic colour" onClick={() => setColor("")}>×</ActionIcon> : undefined}
          />
          <NumberInput label="Approvals required" description="0 = none" w={160} min={0} max={10} disabled={!canEdit} value={req} onChange={(v) => setReq(Number(v) || 0)} />
          <TagsInput label="Approvers" description="Only these users, who also hold approve access" w={260} disabled={!canEdit} data={candidates} value={approvers} onChange={setApprovers} placeholder={approvers.length ? undefined : "none: nobody can approve"} />
          <Switch label="Direct edits" description="Off: promotion only" disabled={!canEdit} checked={direct} onChange={(e) => setDirect(e.currentTarget.checked)} />
          <TagsInput label="Can promote to" description="* = any" w={200} disabled={!canEdit} data={["*", ...others]} value={promotesTo} onChange={setPromotesTo} />
          <TagsInput label="Can copy from" description="Higher envs allowed to copy into this one" w={220} disabled={!canEdit} data={others} value={copyFrom} onChange={setCopyFrom} />
          {canEdit && (
            <>
              <Button disabled={!dirty} loading={save.isPending} onClick={() => save.mutate()}>
                Save
              </Button>
              <Group gap={2}>
                <ActionIcon variant="default" size="lg" aria-label="Move earlier" disabled={index === 0 || busy} onClick={() => move(-1)}>
                  <IconArrowUp size={16} />
                </ActionIcon>
                <ActionIcon variant="default" size="lg" aria-label="Move later" disabled={index === count - 1 || busy} onClick={() => move(1)}>
                  <IconArrowDown size={16} />
                </ActionIcon>
              </Group>
            </>
          )}
        </Group>
      </Group>
    </Card>
  );
}

function AddEnv() {
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const [color, setColor] = useState("");
  const [req, setReq] = useState<number>(0);
  const [approvers, setApprovers] = useState<string[]>([]);
  const candidates = useApproverCandidates(true);
  const m = useMutation({
    mutationFn: () => post("/v1/environments", { name, color: color || undefined, required_approvals: req, approvers }),
    onSuccess: () => {
      notifyOk(`Added ${name} to the end of the pipeline`);
      setName("");
      setColor("");
      setReq(0);
      setApprovers([]);
      void qc.invalidateQueries({ queryKey: ["env-details"] });
      void qc.invalidateQueries({ queryKey: ["environments"] });
    },
    onError: (e) => notifyError(e, "Could not create"),
  });
  return (
    <Card padding="md" style={{ borderStyle: "dashed" }}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (name) m.mutate();
        }}
      >
        <Group align="flex-end" wrap="wrap">
          <TextInput label="New environment" placeholder="a-z 0-9 - _ ." value={name} onChange={(e) => setName(e.currentTarget.value)} />
          <ColorInput label="Colour" w={170} format="hex" swatches={swatches} placeholder="Automatic" value={color} onChange={setColor} />
          <NumberInput label="Approvals required" w={160} min={0} max={10} value={req} onChange={(v) => setReq(Number(v) || 0)} />
          <TagsInput label="Approvers" w={260} data={candidates} value={approvers} onChange={setApprovers} />
          <Button type="submit" loading={m.isPending} disabled={!name}>
            Add to pipeline
          </Button>
        </Group>
      </form>
    </Card>
  );
}

function Pipeline() {
  const { isAdmin } = useAuth();
  const qc = useQueryClient();
  const q = useEnvDetails();
  const envs = q.data ?? [];
  const reorder = useMutation({
    mutationFn: (order: string[]) => put("/v1/environments/order", { order }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["env-details"] });
      void qc.invalidateQueries({ queryKey: ["environments"] });
    },
    onError: (e) => notifyError(e, "Could not reorder"),
  });
  const move = (i: number, dir: -1 | 1) => {
    const order = envs.map((e) => e.name);
    [order[i], order[i + dir]] = [order[i + dir], order[i]];
    reorder.mutate(order);
  };
  return (
    <Stack>
      <div>
        <Title order={4}>Environments: the promotion pipeline</Title>
        <Text size="sm" c="dimmed" mb="sm">
          Configs move left to right. An environment with approvals required can only be changed by promotion, and each promotion needs that many different people to approve it, admins included. The person who requested it may be one of them.
        </Text>
        {envs.length > 0 && <PipelineStrip envs={envs} />}
      </div>
      {envs.map((e, i) => (
        <EnvRow key={`${e.name}-${e.color}-${e.required_approvals}-${e.direct_writes}-${e.promotes_to}-${e.copy_from}`} env={e} others={envs.filter((x) => x.name !== e.name).map((x) => x.name)} index={i} count={envs.length} canEdit={isAdmin} move={(d) => move(i, d)} busy={reorder.isPending} />
      ))}
      {envs.length === 0 && (
        <Text size="sm" c="dimmed">
          No environments yet{isAdmin ? "; add the first stage below (usually dev)." : "."}
        </Text>
      )}
      {isAdmin && <AddEnv />}
    </Stack>
  );
}

function TagRow({ tag, canEdit }: { tag: Tag; canEdit: boolean }) {
  const qc = useQueryClient();
  const save = useMutation({
    mutationFn: (color: string) => put(`/v1/tags/${tag.name}`, { color }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["tags"] }),
    onError: (e) => notifyError(e, "Could not save"),
  });
  return (
    <Group justify="space-between" wrap="nowrap">
      <Group gap="sm">
        <TagBadge name={tag.name} />
        <Text size="xs" c="dimmed">
          {tag.uses} flag{tag.uses === 1 ? "" : "s"}
        </Text>
      </Group>
      <ColorInput w={170} size="xs" disabled={!canEdit} format="hex" swatches={[...swatches, "#000000", "#ffffff"]} placeholder="Automatic" defaultValue={tag.color ?? ""} onChangeEnd={(v) => save.mutate(v)} />
    </Group>
  );
}
function Tags() {
  const tags = useTags().data ?? [];
  return (
    <Stack gap="xs">
      <div>
        <Title order={4}>Tags</Title>
        <Text size="sm" c="dimmed">
          Labels for flags. Anyone who can edit a flag can add tags to it; new names are created on the spot. Only a tag's creator or an admin can change its colour. Text switches between black and white to stay readable on the chosen colour.
        </Text>
      </div>
      {tags.map((t) => (
        <TagRow key={`${t.name}-${t.color}`} tag={t} canEdit={t.can_edit} />
      ))}
    </Stack>
  );
}
export default function Settings() {
  const { isAdmin } = useAuth();
  return (
    <Stack gap="xl">
      <PageHeader
        title="Namespaces & environments"
        description={`Namespaces group flags by team or product; environments are the ordered stages configs are promoted through. ${isAdmin ? "" : "Only admins can change these."}`}
      />
      <Pipeline />
      <SimpleGrid cols={{ base: 1, md: 2 }}>
        <Namespaces />
        <Tags />
      </SimpleGrid>
    </Stack>
  );
}
