import { Group, Loader, Popover, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { IconFlask, IconSearch, IconToggleRight, type Icon } from "@tabler/icons-react";
import { useEffect, useMemo, useState } from "react";
import type { Flag } from "../types";

/** Most icons the picker renders at once. Each shown icon loads its own small module. */
const MAX_SHOWN = 120;

// The name-to-module map (~450 KB) and the name list (~140 KB) are split into their own chunks.
// They load on first use, so the main bundle does not carry the whole Tabler set.
let namesP: Promise<string[]> | undefined;
function loadNames(): Promise<string[]> {
  namesP ??= import("@tabler/icons-react/icons-list").then((m) => m.default);
  return namesP;
}

const loaded = new Map<string, Promise<Icon | null>>();

/** Loads one Tabler icon by name. Resolves null for an unknown name. Each icon loads once. */
function loadIcon(name: string): Promise<Icon | null> {
  let p = loaded.get(name);
  if (!p) {
    p = import("@tabler/icons-react/dynamic-imports").then(async ({ default: map }) => {
      const load = map[name];
      return load ? ((await load()).default as Icon) : null;
    });
    loaded.set(name, p);
  }
  return p;
}

/** All icon names, or [] until the list has loaded. */
function useIconNames(): string[] {
  const [names, setNames] = useState<string[]>([]);
  useEffect(() => {
    void loadNames().then(setNames);
  }, []);
  return names;
}

/** The icon for a stored name, or null while it loads or when the name is unknown. */
function useNamedIcon(name: string | null | undefined): Icon | null {
  const [icon, setIcon] = useState<Icon | null>(null);
  useEffect(() => {
    let live = true;
    if (!name) {
      setIcon(null);
      return;
    }
    void loadIcon(name).then((I) => live && setIcon(() => I));
    return () => {
      live = false;
    };
  }, [name]);
  return icon;
}

/** Icon for a flag: the chosen Tabler icon, else the default for the kind (toggle for boolean, flask for A/B/n). */
export function FlagIcon({ icon, kind, size, stroke = 1.7 }: { icon: string | null | undefined; kind: Flag["kind"]; size: number; stroke?: number }) {
  const chosen = useNamedIcon(icon);
  const Fallback = kind === "boolean" ? IconToggleRight : IconFlask;
  const I = chosen ?? Fallback;
  return <I size={size} stroke={stroke} />;
}

/** Keeps icons whose name contains every word of the query. "cart" matches "shopping-cart". */
export function matchIcons(names: string[], query: string): string[] {
  const words = query.toLowerCase().split(/[\s-]+/).filter(Boolean);
  if (!words.length) return names;
  return names.filter((n) => words.every((w) => n.includes(w)));
}

function IconCell({ name, onPick, active }: { name: string; onPick: (name: string) => void; active: boolean }) {
  const I = useNamedIcon(name);
  return (
    <Tooltip label={name} openDelay={300}>
      <UnstyledButton
        aria-label={name}
        aria-pressed={active}
        onClick={() => onPick(name)}
        style={{ padding: 6, borderRadius: 6, outline: active ? "2px solid var(--mantine-primary-color-filled)" : undefined, width: 36, height: 36, display: "grid", placeItems: "center" }}
      >
        {I && <I size={20} />}
      </UnstyledButton>
    </Tooltip>
  );
}

export function IconPicker({ value, kind, onChange, disabled }: { value: string | null | undefined; kind: Flag["kind"]; onChange: (icon: string | null) => void; disabled?: boolean }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const names = useIconNames();
  const matches = useMemo(() => matchIcons(names, query), [names, query]);
  const shown = matches.slice(0, MAX_SHOWN);
  const pick = (name: string | null) => {
    onChange(name);
    setOpen(false);
    setQuery("");
  };
  return (
    <Popover opened={open} onChange={setOpen} withArrow position="bottom-start" width={340} trapFocus>
      <Popover.Target>
        <Tooltip label="Change icon" disabled={disabled}>
          <UnstyledButton aria-label="Change icon" disabled={disabled} onClick={() => setOpen((o) => !o)} style={{ display: "inline-flex" }}>
            <FlagIcon icon={value} kind={kind} size={22} />
          </UnstyledButton>
        </Tooltip>
      </Popover.Target>
      <Popover.Dropdown>
        <Stack gap="xs">
          <TextInput
            placeholder={names.length ? `Search ${names.length.toLocaleString()} icons, e.g. rocket or cart` : "Loading icons…"}
            aria-label="Search icons"
            leftSection={<IconSearch size={14} />}
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
            data-autofocus
          />
          <ScrollArea h={260} type="auto">
            {!names.length && <Loader size="sm" m="sm" />}
            <Group gap={4} align="flex-start">
              {shown.map((n) => (
                <IconCell key={n} name={n} active={value === n} onPick={pick} />
              ))}
            </Group>
            {!shown.length && (
              <Text size="sm" c="dimmed" p="xs">
                No icon matches "{query}".
              </Text>
            )}
          </ScrollArea>
          <Text size="xs" c="dimmed">
            {matches.length > MAX_SHOWN ? `Showing ${MAX_SHOWN} of ${matches.length}. Refine the search.` : `${matches.length} icons.`}
          </Text>
          {value && (
            <UnstyledButton fz="xs" c="dimmed" onClick={() => pick(null)}>
              Reset to default
            </UnstyledButton>
          )}
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}
