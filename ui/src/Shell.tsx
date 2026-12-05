import { ActionIcon, AppShell, Badge, Burger, Group, Menu, NavLink, Select, Text, UnstyledButton, useComputedColorScheme, useMantineColorScheme } from "@mantine/core";
import { useDisclosure, useHotkeys } from "@mantine/hooks";
import { IconApi, IconBook, IconChartBar, IconChecklist, IconExternalLink, IconFlag, IconHistory, IconKey, IconLayoutDashboard, IconLogout, IconMoon, IconSearch, IconSettings, IconSun, IconTool, IconUser, IconUsers } from "@tabler/icons-react";
import type { Icon } from "@tabler/icons-react";
import { useMemo } from "react";
import { NavLink as RouterLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "./auth";
import { CommandPalette } from "./components/CommandPalette";
import { Brand } from "./components/ui";
import { UserAvatar } from "./components/UserAvatar";
import { config } from "./config";
import { useApprovals } from "./hooks";
import { useNs } from "./ns";

interface Item {
  to: string;
  label: string;
  icon: Icon;
  badge?: number;
}

export default function Shell() {
  const [opened, { toggle, close }] = useDisclosure();
  const [searching, search] = useDisclosure();
  const { user, logout, isAdmin } = useAuth();
  const { ns, setNs, namespaces } = useNs();
  const nav = useNavigate();
  const loc = useLocation();
  const { setColorScheme } = useMantineColorScheme();
  const scheme = useComputedColorScheme("light");
  const pending = useApprovals("pending", 30_000).data?.length ?? 0;
  const p = user!.permissions;
  useHotkeys([["mod+K", () => (searching ? search.close() : search.open())]], []);

  const groups: { title: string; items: Item[] }[] = [
    {
      title: "Build",
      items: [
        { to: "/overview", label: "Overview", icon: IconLayoutDashboard },
        { to: "/flags", label: "Flags", icon: IconFlag },
        { to: "/approvals", label: "Approvals", icon: IconChecklist, badge: pending },
      ],
    },
    {
      title: "Govern",
      items: [
        { to: "/analytics", label: "Analytics", icon: IconChartBar },
        { to: "/audit", label: "Audit log", icon: IconHistory },
        { to: "/settings", label: "Namespaces & envs", icon: IconSettings },
        ...(isAdmin ? [{ to: "/system", label: "System", icon: IconTool }] : []),
      ],
    },
    {
      title: "Access",
      items: [
        { to: "/keys", label: "API keys", icon: IconKey },
        ...(isAdmin || p.add_users || p.delete_users ? [{ to: "/users", label: "Users", icon: IconUsers }] : []),
      ],
    },
    { title: "Reference", items: [{ to: "/api-docs", label: "API reference", icon: IconApi }] },
  ];
  const pages = useMemo(() => [...groups.flatMap((g) => g.items.map((i) => ({ label: i.label, hint: "page", to: i.to, icon: i.icon }))), { label: "Account & passkeys", hint: "page", to: "/account", icon: IconUser }], [pending, isAdmin]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <AppShell header={{ height: 56 }} navbar={{ width: 248, breakpoint: "sm", collapsed: { mobile: !opened } }} padding={{ base: "md", sm: "xl" }}>
      <AppShell.Header withBorder>
        <Group h="100%" px="md" justify="space-between" wrap="nowrap">
          <Group gap="sm" wrap="nowrap">
            <Burger opened={opened} onClick={toggle} hiddenFrom="sm" size="sm" aria-label="Menu" />
            <Group hiddenFrom="sm">
              <Brand size={26} />
            </Group>
          </Group>
          <Group gap="xs" wrap="nowrap">
            <UnstyledButton
              onClick={search.open}
              aria-label="Search"
              px="sm"
              py={6}
              style={{ border: "1px solid var(--mantine-color-default-border)", borderRadius: 10, background: "var(--mantine-color-default)", minWidth: 220 }}
              visibleFrom="xs"
            >
              <Group justify="space-between" wrap="nowrap">
                <Group gap={8} wrap="nowrap">
                  <IconSearch size={15} opacity={0.6} />
                  <Text size="sm" c="dimmed">
                    Search…
                  </Text>
                </Group>
                <span className="ab-kbd">⌘K</span>
              </Group>
            </UnstyledButton>
            <ActionIcon variant="subtle" color="gray" size="lg" hiddenFrom="xs" aria-label="Search" onClick={search.open}>
              <IconSearch size={18} />
            </ActionIcon>
            <ActionIcon variant="subtle" color="gray" size="lg" aria-label="Toggle color scheme" onClick={() => setColorScheme(scheme === "dark" ? "light" : "dark")}>
              {scheme === "dark" ? <IconSun size={18} /> : <IconMoon size={18} />}
            </ActionIcon>
            <Menu position="bottom-end" width={220} shadow="md">
              <Menu.Target>
                <UnstyledButton aria-label="Account menu">
                  <UserAvatar user={user!} size="md" />
                </UnstyledButton>
              </Menu.Target>
              <Menu.Dropdown>
                <Menu.Label>
                  Signed in as <b>{user!.username}</b>
                </Menu.Label>
                <Menu.Item leftSection={<IconUser size={14} />} onClick={() => nav("/account")}>
                  Account & passkeys
                </Menu.Item>
                <Menu.Item leftSection={<IconBook size={14} />} rightSection={<IconExternalLink size={12} />} component="a" href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer">
                  Documentation
                </Menu.Item>
                <Menu.Divider />
                <Menu.Item color="red" leftSection={<IconLogout size={14} />} onClick={() => void logout()}>
                  Sign out
                </Menu.Item>
              </Menu.Dropdown>
            </Menu>
          </Group>
        </Group>
      </AppShell.Header>

      <AppShell.Navbar p="sm" className="ab-nav" withBorder={false}>
        <AppShell.Section visibleFrom="sm" px={6} pt={4} pb="sm">
          <Brand />
        </AppShell.Section>
        <AppShell.Section>
          <Select
            label="Namespace"
            size="xs"
            allowDeselect={false}
            data={namespaces.length ? namespaces : [ns]}
            value={ns}
            onChange={(v) => v && setNs(v)}
            px={4}
            styles={{ label: { fontSize: 11, fontWeight: 700, letterSpacing: "0.08em", textTransform: "uppercase", color: "var(--mantine-color-dimmed)", marginBottom: 4 } }}
          />
        </AppShell.Section>
        <AppShell.Section grow mt={4} style={{ overflowY: "auto" }}>
          {groups.map((g) => (
            <div key={g.title}>
              <div className="ab-section">{g.title}</div>
              {g.items.map((i) => (
                <NavLink
                  key={i.to}
                  className="ab-navlink"
                  component={RouterLink}
                  to={i.to}
                  active={loc.pathname.startsWith(i.to)}
                  label={i.label}
                  leftSection={<i.icon size={18} stroke={1.7} />}
                  rightSection={i.badge ? <Badge size="sm" circle color="yellow">{i.badge}</Badge> : null}
                  onClick={close}
                />
              ))}
            </div>
          ))}
        </AppShell.Section>
        <AppShell.Section pt="sm">
          <NavLink className="ab-navlink" label="Documentation" component="a" href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer" leftSection={<IconBook size={18} stroke={1.7} />} rightSection={<IconExternalLink size={13} opacity={0.5} />} />
        </AppShell.Section>
      </AppShell.Navbar>

      <AppShell.Main>
        <div key={loc.pathname} className="ab-page">
          <Outlet />
        </div>
      </AppShell.Main>
      <CommandPalette opened={searching} onClose={search.close} pages={pages} />
    </AppShell>
  );
}
