import { Accordion, Alert, Badge, Button, Group, Modal, MultiSelect, Select, Stack, Text, Textarea } from "@mantine/core";
import { IconArrowRight, IconInfoCircle } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { post } from "../api";
import { JsonDiff } from "./JsonDiff";
import { useEnvDetails, useEnvironments, useFlags } from "../hooks";
import type { PromoteResult } from "../types";
import { notifyError, notifyOk } from "../util";

interface Props {
  ns: string;
  opened: boolean;
  onClose: () => void;
  /** Promote just this flag (from the flag page). Otherwise pick flags, or promote all. */
  fixedFlag?: string;
  /** Preselect this source environment (the one being viewed). */
  defaultFrom?: string;
}

/** Copy configs from one environment to another: preview the diff first, then apply (or request approval). */
export function PromoteModal({ ns, opened, onClose, fixedFlag, defaultFrom }: Props) {
  const qc = useQueryClient();
  const envs = useEnvironments();
  const flags = useFlags(ns);
  const details = useEnvDetails().data ?? [];
  // same rule as the server: `from` lists `to` as a target, or `to` accepts copies from `from`
  const allowed = (f: string | null, t: string) => {
    const a = details.find((d) => d.name === f), b = details.find((d) => d.name === t);
    return !a || !b || a.promotes_to.some((x) => x === "*" || x === t) || b.copy_from.includes(f!);
  };
  const [from, setFrom] = useState<string | null>(defaultFrom ?? null);
  const [to, setTo] = useState<string | null>(null);
  // each time the modal opens, start from the environment being viewed and suggest the next stage
  useEffect(() => {
    if (!opened || !defaultFrom) return;
    const next = (envs.data ?? [])[(envs.data ?? []).indexOf(defaultFrom) + 1];
    setFrom(defaultFrom);
    setTo(next && allowed(defaultFrom, next) ? next : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [opened, defaultFrom, envs.data, details.length]);
  const [selected, setSelected] = useState<string[]>([]);
  const [preview, setPreview] = useState<PromoteResult | null>(null);
  const [pending, setPending] = useState<string | null>(null);
  const [reason, setReason] = useState("");

  const body = (dry_run: boolean) => ({ from, to, flags: fixedFlag ? [fixedFlag] : selected.length ? selected : undefined, dry_run, reason: dry_run ? undefined : reason.trim() || undefined });
  const previewM = useMutation({
    mutationFn: () => post<PromoteResult>(`/v1/namespaces/${ns}/promote`, body(true)),
    onSuccess: setPreview,
    onError: (e) => notifyError(e, "Could not preview"),
  });
  const runM = useMutation({
    mutationFn: () => post<PromoteResult>(`/v1/namespaces/${ns}/promote`, body(false)),
    onSuccess: (r) => {
      void qc.invalidateQueries({ queryKey: ["flag"] });
      void qc.invalidateQueries({ queryKey: ["flags"] });
      void qc.invalidateQueries({ queryKey: ["approvals"] });
      if (r.pending_approval) {
        setPending(r.pending_approval);
        notifyOk(`Needs ${r.required_approvals} approval${r.required_approvals > 1 ? "s" : ""}.`, "Approval requested");
      } else {
        notifyOk(`Promoted to ${to}`);
        close();
      }
    },
    onError: (e) => notifyError(e, "Could not promote"),
  });

  const reset = () => {
    setPreview(null);
    setPending(null);
  };
  const order = envs.data ?? [];
  const close = () => {
    reset();
    setReason("");
    onClose();
  };
  const required = preview?.required_approvals ?? 0;
  const needsApproval = required > 0;
  const skipped = from && to ? order.slice(order.indexOf(from) + 1, order.indexOf(to)) : [];
  const changed = preview?.results.filter((r) => r.changed) ?? [];

  return (
    <Modal opened={opened} onClose={close} title={fixedFlag ? `Promote ${fixedFlag}` : `Promote flags in ${ns}`} size="lg">
      <Stack>
        <Group grow align="flex-end">
          <Select
            label="From"
            placeholder="Source environment"
            data={envs.data ?? []}
            value={from}
            onChange={(v) => {
              setFrom(v);
              // the pipeline suggests the next stage
              const next = v ? order[order.indexOf(v) + 1] : undefined;
              if (next && v && allowed(v, next) && (!to || to === v)) setTo(next);
              else if (to && v && !allowed(v, to)) setTo(null);
              reset();
            }}
          />
          <Select
            label="To"
            placeholder="Target environment"
            data={(envs.data ?? []).filter((e) => e !== from && (!from || allowed(from, e)))}
            value={to}
            onChange={(v) => {
              setTo(v);
              reset();
            }}
          />
        </Group>
        {!fixedFlag && (
          <MultiSelect
            label="Flags"
            description="Leave empty to promote every flag configured in the source environment."
            placeholder="All flags"
            data={(flags.data ?? []).map((f) => f.key)}
            value={selected}
            searchable
            clearable
            onChange={(v) => {
              setSelected(v);
              reset();
            }}
          />
        )}
        {skipped.length > 0 && (
          <Text size="xs" c="yellow.8">
            This skips {skipped.join(", ")} in the pipeline.
          </Text>
        )}
        <Button variant="default" disabled={!from || !to} loading={previewM.isPending} onClick={() => previewM.mutate()}>
          Preview changes
        </Button>

        {preview && (
          <>
            {changed.length === 0 ? (
              <Alert color="gray" icon={<IconInfoCircle size={16} />}>
                Nothing to promote: {to} already matches {from} for these flags.
              </Alert>
            ) : (
              <Accordion variant="contained">
                {preview.results.map((r) => (
                  <Accordion.Item key={r.flag} value={r.flag}>
                    <Accordion.Control>
                      <Group gap="xs">
                        <Text fw={500}>{r.flag}</Text>
                        <Badge color={r.changed ? "orange" : "gray"} variant="light">
                          {r.changed ? (r.before ? "will change" : "new in " + to) : "no change"}
                        </Badge>
                      </Group>
                    </Accordion.Control>
                    <Accordion.Panel>
                      <JsonDiff before={r.before} after={r.after} leftLabel={`Now in ${to}`} rightLabel={`After (from ${from})`} />
                    </Accordion.Panel>
                  </Accordion.Item>
                ))}
              </Accordion>
            )}
            {needsApproval && changed.length > 0 && (
              <>
                <Alert color="yellow" icon={<IconInfoCircle size={16} />}>
                  <b>{to}</b> needs {required} approval{required > 1 ? "s" : ""}, each from a different person. This creates a request; nothing is applied until it has them. You can approve your own request if you have permission.
                </Alert>
                <Textarea label="Reason" description="Reviewers see it." placeholder="Why this change?" required autosize minRows={2} maxLength={1000} value={reason} onChange={(e) => setReason(e.currentTarget.value)} />
              </>
            )}
            {pending ? (
              <Alert color="teal">
                Request created. <Link to="/approvals">View approvals</Link>
              </Alert>
            ) : (
              <Group justify="flex-end">
                <Button variant="subtle" onClick={close}>
                  Cancel
                </Button>
                <Button rightSection={<IconArrowRight size={16} />} disabled={changed.length === 0 || (needsApproval && !reason.trim())} loading={runM.isPending} onClick={() => runM.mutate()}>
                  {needsApproval ? "Request approval" : `Promote to ${to}`}
                </Button>
              </Group>
            )}
          </>
        )}
      </Stack>
    </Modal>
  );
}
