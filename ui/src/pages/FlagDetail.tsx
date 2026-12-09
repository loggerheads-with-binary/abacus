import { Alert, Badge, Button, Code, Group, Loader, Stack, TagsInput } from "@mantine/core";
import { Tabs } from "../components/kit/Tabs";
import { useDisclosure } from "@mantine/hooks";
import { IconChecklist, IconGitMerge, IconHistory, IconVersions, IconListDetails, IconTrash } from "@tabler/icons-react";
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "react-router-dom";
import { del, put } from "../api";
import { useAuth } from "../auth";
import { ConfigEditor } from "../components/ConfigEditor";
import { EnvDot, PageHeader, StateBadge, TagBadge } from "../components/ui";
import { AccessLog } from "../components/flag/AccessLog";
import { FlagApprovals } from "../components/flag/FlagApprovals";
import { HistoryTab } from "../components/flag/HistoryTab";
import { VersionsTab } from "../components/flag/VersionsTab";
import { PromoteModal } from "../components/PromoteModal";
import { IconPicker } from "../components/FlagIcon";
import { variantColor } from "../components/Split";
import { useEnvDetails, useEnvironments, useFlag, useTags } from "../hooks";
import { covers, notifyError, notifyOk, showValue } from "../util";

export default function FlagDetail() {
  const { ns = "", key = "" } = useParams();
  const q = useFlag(ns, key);
  const envs = useEnvironments();
  const details = useEnvDetails();
  const knownTags = useTags();
  const [editingTags, t] = useDisclosure();
  const saveTags = useMutation({
    mutationFn: (tags: string[]) => put(`/v1/namespaces/${ns}/flags/${key}/tags`, { tags }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["flag", ns, key] });
      void qc.invalidateQueries({ queryKey: ["flags", ns] });
      void qc.invalidateQueries({ queryKey: ["tags"] });
    },
    onError: (e) => notifyError(e, "Could not save tags"),
  });
  const saveIcon = useMutation({
    mutationFn: (icon: string | null) => put(`/v1/namespaces/${ns}/flags/${key}/icon`, { icon }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["flag", ns, key] });
      void qc.invalidateQueries({ queryKey: ["flags", ns] });
    },
    onError: (e) => notifyError(e, "Could not save icon"),
  });
  const { user } = useAuth();
  const nav = useNavigate();
  const qc = useQueryClient();
  const [promoting, p] = useDisclosure();
  // controlled so the sliding underline (which re-measures on render) follows the selection, and promote can default to it
  const [activeEnv, setActiveEnv] = useState<string | null>(null);
  const remove = useMutation({
    mutationFn: () => del(`/v1/namespaces/${ns}/flags/${key}`),
    onSuccess: () => {
      notifyOk(`Deleted ${key}`);
      void qc.invalidateQueries({ queryKey: ["flags", ns] });
      nav("/flags");
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });

  if (q.isLoading || envs.isLoading) return <Loader />;
  if (q.isError) return <Alert color="red">{q.error.message}</Alert>;
  const { flag, environments } = q.data!;
  const perms = user!.permissions;
  const envList = envs.data ?? [];
  const keys = flag.variants.map((v) => v.key);
  const lockReason = (env: string) => {
    if (!perms.write || !covers(perms.namespaces, ns) || !covers(perms.environments, env) || !covers(perms.edit_namespaces, ns) || !covers(perms.edit_environments, env)) return `You have read-only access to ${env}.`;
    if (details.data?.find((d) => d.name === env)?.direct_writes === false) return `${env} only accepts promotion. Edit another environment, then promote it here.`;
    if (covers(perms.approval_envs, env)) return `Changes to ${env} need approval. Edit another environment, then promote it here.`;
    return undefined;
  };

  return (
    <Stack gap="lg">
      <PageHeader
        crumb={
          <>
            <Link to="/flags" style={{ color: "inherit" }}>
              Flags
            </Link>{" "}
            / {ns}
          </>
        }
        title={
          <Group gap="sm">
            <IconPicker value={flag.icon} kind={flag.kind} disabled={!perms.write || !covers(perms.namespaces, ns) || !covers(perms.edit_namespaces, ns)} onChange={(i) => saveIcon.mutate(i)} />
            {flag.key}
            <Badge variant="light" color={flag.kind === "boolean" ? "brand" : "grape"} size="lg">
              {flag.kind === "boolean" ? "boolean" : "A/B/n"}
            </Badge>
          </Group>
        }
        description={flag.description || undefined}
        actions={
          <>
            <Button variant="default" leftSection={<IconGitMerge size={16} />} disabled={!perms.write} onClick={p.open}>
              Promote…
            </Button>
            <Button
              variant="subtle"
              color="red"
              leftSection={<IconTrash size={16} />}
              disabled={!perms.write}
              loading={remove.isPending}
              onClick={() => window.confirm(`Delete ${key} and its configuration in every environment? This cannot be undone.`) && remove.mutate()}
            >
              Delete
            </Button>
          </>
        }
      />
      <Group gap={6} align="center">
        {editingTags ? (
          <TagsInput
            w={360}
            size="xs"
            placeholder="Add a tag, Enter"
            data={(knownTags.data ?? []).map((x) => x.name)}
            defaultValue={flag.tags}
            maxTags={10}
            data-autofocus
            onChange={(v) => saveTags.mutate(v)}
            onBlur={t.close}
          />
        ) : (
          <>
            {flag.tags.map((x) => (
              <TagBadge key={x} name={x} />
            ))}
            {perms.write && covers(perms.edit_namespaces, ns) && covers(perms.namespaces, ns) && (
              <Button variant="subtle" size="compact-xs" onClick={t.open}>
                {flag.tags.length ? "Edit tags" : "Add tags"}
              </Button>
            )}
          </>
        )}
      </Group>
      <Group gap={8}>
        {flag.variants.map((v) => (
          <Badge key={v.key} variant="light" color={variantColor(keys, v.key)} size="lg" tt="none" leftSection={<span style={{ width: 8, height: 8, borderRadius: "50%", background: "currentColor", display: "block" }} />}>
            {v.key}
            {showValue(v.value) !== v.key && (
              <>
                {" → "}
                <Code>{showValue(v.value)}</Code>
              </>
            )}
          </Badge>
        ))}
      </Group>

      {envList.length === 0 ? (
        <Alert color="blue">No environments are visible to you yet. An admin creates them under System.</Alert>
      ) : (
        <Tabs value={activeEnv ?? envList[0]} onChange={setActiveEnv} keepMounted={false}>
          <Tabs.List>
            {envList.map((e) => (
              <Tabs.Tab key={e} value={e} leftSection={<EnvDot name={e} />} rightSection={environments[e] ? <Group gap={6} wrap="nowrap"><StateBadge state={environments[e].config.enabled ? "on" : "off"} size="sm" /><Badge size="xs" variant="light" color="gray">v{environments[e].version}</Badge></Group> : <StateBadge state="unset" size="sm" />}>
                {e}
              </Tabs.Tab>
            ))}
          </Tabs.List>
          {envList.map((e) => (
            <Tabs.Panel key={e} value={e} pt="md">
              {/* remount on version change so the form always reflects what is saved */}
              <ConfigEditor
                key={`${e}-${environments[e]?.version ?? 0}`}
                flag={flag}
                env={e}
                existing={environments[e]}
                locked={lockReason(e)}
                extraTabs={[
                  { value: "access", label: "Access log", icon: <IconListDetails size={16} />, panel: <AccessLog flag={flag} env={e} /> },
                  { value: "history", label: "History", icon: <IconHistory size={16} />, panel: <HistoryTab flag={flag} env={e} /> },
                  { value: "versions", label: "Versions", icon: <IconVersions size={16} />, panel: <VersionsTab flag={flag} env={e} /> },
                  { value: "approvals", label: "Approvals", icon: <IconChecklist size={16} />, panel: <FlagApprovals flag={flag} env={e} /> },
                ]}
              />
            </Tabs.Panel>
          ))}
        </Tabs>
      )}

      <PromoteModal ns={ns} fixedFlag={key} defaultFrom={activeEnv ?? envList[0]} opened={promoting} onClose={p.close} />
    </Stack>
  );
}
