import { ActionIcon, Badge, Button, Card, Group, MultiSelect, Select, Stack, TagsInput, Text, TextInput, Title, Tooltip } from "@mantine/core";
import { IconPencil, IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, post, put } from "../api";
import { useAuth } from "../auth";
import { COUNTRIES, uniq } from "../components/TargetingEditor";
import { useCountryGroups, useRegions } from "../hooks";
import type { CountryGroup, Region } from "../types";
import { notifyError, notifyOk } from "../util";

const REGION_NAME = /^[A-Za-z0-9_.-]{1,64}$/;
const GROUP_NAME = /^[A-Z0-9_-]{1,32}$/;

function RegionRow({ region, canEdit }: { region: Region; canEdit: boolean }) {
  const qc = useQueryClient();
  const [description, setDescription] = useState(region.description);
  const [aliases, setAliases] = useState(region.aliases);
  const dirty = description !== region.description || aliases.join("\n") !== region.aliases.join("\n");
  const done = () => void qc.invalidateQueries({ queryKey: ["regions"] });
  const save = useMutation({
    mutationFn: () => put(`/v1/geo/regions/${region.name}`, { description, aliases }),
    onSuccess: () => {
      notifyOk(`Saved ${region.name}`);
      done();
    },
    onError: (e) => notifyError(e, "Could not save"),
  });
  const remove = useMutation({
    mutationFn: () => del(`/v1/geo/regions/${region.name}`),
    onSuccess: () => {
      notifyOk(`Deleted ${region.name}`);
      done();
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });
  return (
    <Card padding="md">
      <Group align="flex-end" wrap="wrap" gap="md">
        <Badge size="lg" variant="light" tt="none" miw={140}>
          {region.name}
        </Badge>
        <TextInput label="Description" w={220} disabled={!canEdit} placeholder="e.g. Mumbai, India" value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <TagsInput label="Aliases" description="Other names for this place. Case does not matter." style={{ flex: 1, minWidth: 260 }} disabled={!canEdit} placeholder="Type, then Enter" value={aliases} onChange={(a) => setAliases(uniq(a))} />
        {canEdit && (
          <>
            <Button disabled={!dirty} loading={save.isPending} onClick={() => save.mutate()}>
              Save
            </Button>
            <Tooltip label="Rules that name this region by its alias stop matching callers that send the region's name, and the other way round">
              <Button variant="subtle" color="red" leftSection={<IconTrash size={14} />} loading={remove.isPending} onClick={() => window.confirm(`Delete ${region.name} and its aliases?`) && remove.mutate()}>
                Delete
              </Button>
            </Tooltip>
          </>
        )}
      </Group>
    </Card>
  );
}

function AddRegion() {
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [aliases, setAliases] = useState<string[]>([]);
  const m = useMutation({
    mutationFn: () => post("/v1/geo/regions", { name, description, aliases }),
    onSuccess: () => {
      notifyOk(`Created ${name}`);
      setName("");
      setDescription("");
      setAliases([]);
      void qc.invalidateQueries({ queryKey: ["regions"] });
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
          <TextInput label="New region" description="The canonical name" placeholder="asia-south-1" w={200} value={name} onChange={(e) => setName(e.currentTarget.value)} error={name && !REGION_NAME.test(name) ? "letters, digits - _ ." : undefined} />
          <TextInput label="Description" w={220} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
          <TagsInput label="Aliases" description="e.g. Mumbai, BOM, Asia/Mumbai" style={{ flex: 1, minWidth: 260 }} value={aliases} onChange={(a) => setAliases(uniq(a))} />
          <Button type="submit" loading={m.isPending} disabled={!REGION_NAME.test(name)}>
            Add region
          </Button>
        </Group>
      </form>
    </Card>
  );
}

export function Regions() {
  const { isAdmin } = useAuth();
  const regions = useRegions().data ?? [];
  return (
    <Stack gap="xs">
      <div>
        <Title order={4}>Regions</Title>
        <Text size="sm" c="dimmed">
          Give a place one canonical name and as many aliases as your systems use, for example asia-south-1 = Mumbai = BOM = Asia/Mumbai. A caller that sends any of them, and a rule that lists any of them, meet at the canonical name. Analytics shows the canonical name. Regions you do not register still work as plain text.
        </Text>
      </div>
      {regions.map((r) => (
        <RegionRow key={`${r.name}-${r.description}-${r.aliases.join()}`} region={r} canEdit={isAdmin} />
      ))}
      {regions.length === 0 && (
        <Text size="sm" c="dimmed">
          No regions registered yet{isAdmin ? "; add the first below." : "."}
        </Text>
      )}
      {isAdmin && <AddRegion />}
    </Stack>
  );
}

function GroupRow({ group, all, canEdit }: { group: CountryGroup; all: CountryGroup[]; canEdit: boolean }) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [description, setDescription] = useState(group.description);
  const [countries, setCountries] = useState(group.countries);
  const editable = canEdit && !group.builtin;
  const dirty = description !== group.description || countries.join() !== group.countries.join();
  const done = () => void qc.invalidateQueries({ queryKey: ["country-groups"] });
  const cancel = () => {
    setDescription(group.description);
    setCountries(group.countries);
    setEditing(false);
  };
  const save = useMutation({
    mutationFn: () => put(`/v1/geo/groups/${group.name}`, { description, countries }),
    onSuccess: () => {
      notifyOk(`Saved ${group.name}`);
      setEditing(false);
      done();
    },
    onError: (e) => notifyError(e, "Could not save"),
  });
  const remove = useMutation({
    mutationFn: () => del(`/v1/geo/groups/${group.name}`),
    onSuccess: () => {
      notifyOk(`Deleted ${group.name}`);
      done();
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });
  const used = !!group.used_by?.length;
  return (
    <Card padding="md">
      <Group align="flex-start" wrap="nowrap" gap="md">
        <Stack gap={4} w={170} style={{ flexShrink: 0 }}>
          <Badge size="lg" variant="light" tt="none" color={group.builtin ? "gray" : "blue"}>
            {group.name}
          </Badge>
          <Text size="xs" c="dimmed">
            {group.builtin ? "Built-In" : "User Defined"} ({group.countries.length})
          </Text>
        </Stack>
        <Stack gap="xs" style={{ flex: 1, minWidth: 0 }}>
          {editing ? (
            <>
              <TextInput label="Description" value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
              <MultiSelect label="Countries" searchable data={COUNTRIES} value={countries} onChange={setCountries} />
              <AddFromGroup all={all} onPick={(c) => setCountries([...new Set([...countries, ...c])].sort())} />
              <Group gap="xs">
                <Button size="xs" disabled={!dirty || !countries.length} loading={save.isPending} onClick={() => save.mutate()}>
                  Save
                </Button>
                <Button size="xs" variant="subtle" onClick={cancel}>
                  Cancel
                </Button>
              </Group>
            </>
          ) : (
            <>
              <Text size="sm">{group.description}</Text>
              <Text size="xs" c="dimmed" style={{ wordBreak: "break-word" }}>
                {group.countries.join(" ")}
              </Text>
            </>
          )}
          {used && (
            <Text size="xs" c="dimmed">
              Used by {group.used_by!.join(", ")}
            </Text>
          )}
        </Stack>
        {editable && !editing && (
          <Group gap={4} wrap="nowrap">
            <Tooltip label="Edit">
              <ActionIcon variant="subtle" color="gray" aria-label={`Edit ${group.name}`} onClick={() => setEditing(true)}>
                <IconPencil size={16} />
              </ActionIcon>
            </Tooltip>
            <Tooltip label={used ? "Remove it from the rules that use it first" : "Delete"}>
              <ActionIcon variant="subtle" color="red" aria-label={`Delete ${group.name}`} disabled={used} loading={remove.isPending} onClick={() => window.confirm(`Delete ${group.name}?`) && remove.mutate()}>
                <IconTrash size={16} />
              </ActionIcon>
            </Tooltip>
          </Group>
        )}
      </Group>
    </Card>
  );
}

/** Copies the countries of an existing group in, so a custom group can start from, say, EU or ASIA. */
function AddFromGroup({ all, onPick }: { all: CountryGroup[]; onPick: (countries: string[]) => void }) {
  const [v, setV] = useState<string | null>(null);
  return (
    <Select
      size="xs"
      w={280}
      placeholder="Add all countries of a group…"
      searchable
      clearable
      data={all.map((g) => ({ value: g.name, label: `${g.name} · ${g.description}` }))}
      value={v}
      onChange={(n) => {
        const g = all.find((x) => x.name === n);
        if (g) onPick(g.countries);
        setV(null);
      }}
    />
  );
}

function AddGroup({ all }: { all: CountryGroup[] }) {
  const qc = useQueryClient();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [countries, setCountries] = useState<string[]>([]);
  const m = useMutation({
    mutationFn: () => post("/v1/geo/groups", { name, description, countries }),
    onSuccess: () => {
      notifyOk(`Created ${name}`);
      setName("");
      setDescription("");
      setCountries([]);
      void qc.invalidateQueries({ queryKey: ["country-groups"] });
    },
    onError: (e) => notifyError(e, "Could not create"),
  });
  const taken = all.some((g) => g.name === name);
  return (
    <Card padding="md" style={{ borderStyle: "dashed" }}>
      <Stack gap="xs">
        <Group align="flex-start" wrap="wrap">
          <TextInput label="New group" description="Capital letters, digits - _" placeholder="NORDICS" w={200} value={name} onChange={(e) => setName(e.currentTarget.value.toUpperCase())} error={name && !GROUP_NAME.test(name) ? "A-Z 0-9 - _, up to 32" : taken ? "Name already used" : undefined} />
          <TextInput label="Description" w={260} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        </Group>
        <MultiSelect label="Countries" searchable data={COUNTRIES} value={countries} onChange={setCountries} />
        <Group>
          <AddFromGroup all={all} onPick={(c) => setCountries([...new Set([...countries, ...c])].sort())} />
          <Button loading={m.isPending} disabled={!GROUP_NAME.test(name) || taken || !countries.length} onClick={() => m.mutate()}>
            Create group
          </Button>
        </Group>
      </Stack>
    </Card>
  );
}

export function CountryGroups() {
  const { isAdmin } = useAuth();
  const groups = useCountryGroups().data ?? [];
  const ordered = [...groups.filter((g) => !g.builtin), ...groups.filter((g) => g.builtin)]; // user defined first
  return (
    <Stack gap="xs">
      <div>
        <Title order={4}>Country groups</Title>
        <Text size="sm" c="dimmed">
          Named sets of countries for targeting rules and segments. The continents (AF, AN, AS, EUROPE, NA, OC, SA), AMERICAS, EU and EEA are built in. Make your own for anything else, such as NORDICS or your sales territories. Changing a group changes every rule that uses it, in every environment, right away. Names such as NA mean North America here, not Namibia.
        </Text>
      </div>
      {ordered.map((g) => (
        <GroupRow key={`${g.name}-${g.description}-${g.countries.join()}`} group={g} all={groups} canEdit={isAdmin} />
      ))}
      {isAdmin && <AddGroup all={groups} />}
    </Stack>
  );
}
