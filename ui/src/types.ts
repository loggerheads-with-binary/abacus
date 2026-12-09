export interface Perms {
  namespaces: string[];
  environments: string[];
  /** Where `write` applies, within the read scope above. */
  edit_namespaces: string[];
  edit_environments: string[];
  write: boolean;
  approval_envs: string[];
  add_users: boolean;
  delete_users: boolean;
  /** RBAC switch: may decide promotions in environments that name them as an approver. */
  approve: boolean;
  /** Version Management: environments where this user may roll a config back. */
  version_envs: string[];
}

export interface User {
  id: string;
  username: string;
  /** Display name, optional. */
  name: string | null;
  /** Login identifier alongside the username, unique when set. */
  email: string | null;
  /** Gravatar image for the email, or null when there is no email. */
  avatar_url: string | null;
  role: "user" | "admin" | "super_admin";
  permissions: Perms;
  has_password: boolean;
  must_change_password: boolean;
  created_by: string | null;
  created_at: string;
  /** Last sign-in by any method; null = never. */
  last_login_at: string | null;
  passkeys?: number;
}

export interface Variant {
  key: string;
  value: unknown;
}

export interface Flag {
  namespace: string;
  key: string;
  kind: "boolean" | "multivariate";
  description: string;
  variants: Variant[];
  tags: string[];
  /** Tabler icon name chosen by the user; null = default for the kind. */
  icon?: string | null;
  /** List response only: per environment the caller can read, whether the flag is on. Missing env = no config yet. */
  states?: Record<string, { enabled: boolean; strategy: string }>;
}
/** A label for flags. `color` is '#rrggbb', or null for an automatic colour. */
export interface Tag {
  name: string;
  color: string | null;
  uses: number;
  /** The caller may recolour it: its creator, or an admin. */
  can_edit: boolean;
}

export interface Bucket {
  variant: string;
  weight: number;
}
export interface Weighted {
  variant: string;
  weight: number;
}
export interface Phase {
  at: string;
  buckets: Bucket[];
}
export interface Change {
  at: string;
  variant: string;
}

export type Stickiness = "id" | "random";

export type Weekday = "Mon" | "Tue" | "Wed" | "Thu" | "Fri" | "Sat" | "Sun";

export type Strategy =
  | { type: "static"; variant: string }
  | { type: "window"; variant: string; default: string; from: string; to: string; timezone: string; days: Weekday[] }
  | { type: "percentage"; stickiness: Stickiness; buckets: Bucket[] }
  | { type: "phased"; stickiness: Stickiness; ramp: "step" | "linear"; steps: Phase[] }
  | { type: "rotation"; variants: Weighted[]; after: "random" | "cycle" | "first" | "last" }
  | { type: "scheduled"; default: string; changes: Change[] };

export interface EnvConfig {
  enabled: boolean;
  off_variant: string | null;
  salt: string | null;
  strategy: Strategy;
  overrides: Record<string, string>;
  /** Targeting rules, first match wins. Omitted by the API when empty. */
  rules?: Rule[];
}

/** A named, reusable group of countries, regions and plans, per namespace. */
export interface Segment {
  name: string;
  description: string;
  countries: string[];
  /** Names of country groups, built-in or custom. */
  country_groups?: string[];
  regions: string[];
  plans: string[];
  /** Nested segments: the subject must also be in at least one of them. */
  segments: string[];
  /** In the segment when it does NOT match the rest. */
  negate: boolean;
  /** Other segments that nest this one. */
  used_by_segments: string[];
  updated_at: string;
  created_by: string | null;
  /** Flag configs that use it. */
  used_by: { flag: string; env: string }[];
}

/** Matches when every non-empty list contains the subject's attribute. */
export interface Rule {
  description?: string;
  /** ISO 3166-1 alpha-2, e.g. "US". */
  countries?: string[];
  /** Names of country groups (built-in such as EU, NA, or custom); count as all their countries. */
  country_groups?: string[];
  /** Opaque sub-country or provider region, e.g. "US-CA" or "asia-south1". A registered region's aliases match too. */
  regions?: string[];
  plans?: string[];
  /** Names of segments in the flag's namespace; matches when the subject is in any. */
  segments?: string[];
  negate?: boolean;
  /** Exactly one of variant / buckets / strategy. */
  variant?: string;
  buckets?: Bucket[];
  /** Any strategy of the application, run for the subjects the rule matches. */
  strategy?: Strategy;
}

/** A group of countries for rules: the built-in continents, AMERICAS, EU and EEA, or one an admin made. */
export interface CountryGroup {
  name: string;
  description: string;
  builtin: boolean;
  countries: string[];
  created_by?: string | null;
  /** Custom groups only: flag configs and segments that use it. */
  used_by?: string[];
}

/** A canonical region and the other names that mean the same place. */
export interface Region {
  name: string;
  description: string;
  aliases: string[];
  created_by: string | null;
  created_at: string;
}

/** A named JSON Schema A/B flags can be bound to. */
export interface JsonSchemaDoc {
  id: string;
  name: string;
  description: string;
  schema: unknown;
  /** Flags bound to it; the API lists most used first. */
  uses: number;
}

export interface FlagDetail {
  flag: Flag;
  schema_id: string | null;
  environments: Record<string, { version: number; config: EnvConfig }>;
}

export interface ApprovalChange {
  flag: string;
  expected_version: number;
  config: EnvConfig;
  /** Set on rollback requests (`from === to`): the version being restored. */
  rollback_to?: number;
}

export interface ApprovalRequest {
  id: string;
  namespace: string;
  from: string;
  to: string;
  status: "pending" | "approved" | "rejected" | "cancelled";
  changes: ApprovalChange[];
  requested_by: string;
  decided_by: string | null;
  decided_at: string | null;
  note: string | null;
  created_at: string;
  /** Why the requester wants it. */
  reason: string;
  /** Approvals needed, fixed when requested. */
  required: number;
  approved: number;
  decisions: ApprovalDecision[];
}

export interface ApprovalDecision {
  by: string;
  decision: "approve" | "reject" | "cancel";
  reason: string;
  at: string;
}

/** One stage of the promotion pipeline. */
export interface EnvInfo {
  name: string;
  /** '#rrggbb', or null for an automatic colour. */
  color: string | null;
  /** Distinct approvers needed to promote into it; 0 = none. */
  required_approvals: number;
  /** Usernames allowed to decide promotions into it (they also need the `approve` permission). */
  approvers: string[];
  position: number;
  /** false = configs here change only by promotion. */
  direct_writes: boolean;
  /** Environments this one may be promoted into ("*" = any). */
  promotes_to: string[];
  /** Environments whose configs may be copied into this one. */
  copy_from: string[];
}

export interface PromoteResult {
  dry_run: boolean;
  pending_approval: string | null;
  required_approvals: number;
  results: { flag: string; changed: boolean; before: EnvConfig | null; after: EnvConfig }[];
}

export interface AuditEntry {
  id: number;
  ts: string;
  actor: string;
  action: string;
  namespace: string | null;
  flag: string | null;
  env: string | null;
  old: unknown;
  new: unknown;
}

export interface ApiKey {
  id: string;
  name: string;
  role: "read" | "write" | "admin";
  namespaces: string[];
  environments: string[];
  edit_namespaces: string[];
  edit_environments: string[];
  approval_envs: string[];
  revoked: boolean;
  created_at: string;
  created_by: string | null;
  kind: KeyKind;
  expires_at: string | null;
  expired: boolean;
  default_namespace: string | null;
  default_environment: string | null;
  tags: string[];
  allowed_ips: string[];
}

export interface AccessKey {
  id: string;
  generator_id: string;
  generator_name: string;
  role: "read" | "write" | "admin";
  namespaces: string[];
  environments: string[];
  revoked: boolean;
  generator_revoked: boolean;
  created_at: string;
  created_by: string | null;
  expires_at: string;
  expired: boolean;
  allowed_ips: string[];
  /** From the access log; calls made before migration 0018 are not counted. */
  calls: number;
  last_used: string | null;
  ips: string | null;
}

export type KeyKind = "user" | "service" | "client" | "generator" | "access";

export interface KeyUsageRow {
  key_name: string;
  calls: number;
  ok: number;
  failed: number;
  ips: number;
  clients: number;
  first_seen: string;
  last_seen: string;
  ip_list: string | null;
}

export interface EvaluateResult {
  event_id: string | null;
  namespace: string;
  environment: string;
  flag: string;
  variant: string;
  value: unknown;
  reason: string;
  /** 0-based index of the targeting rule that matched, or null. */
  rule: number | null;
  version: number;
}

export interface PasskeyInfo {
  id: string;
  name: string;
  created_at: string;
  last_used_at: string | null;
}

/** One evaluation, as stored in the access log. */
export interface AccessRow {
  id: number;
  ts: string;
  namespace: string;
  flag: string;
  env: string;
  event_id: string | null;
  /** A hash of the subject by default (see ABACUS_ACCESS_LOG_SUBJECTS). */
  subject_id: string | null;
  attempt: number | null;
  variant: string;
  value: unknown;
  reason: string;
  version: number;
  actor: string;
  /** ok, unknown_flag or kind_mismatch. */
  outcome: "ok" | "unknown_flag" | "kind_mismatch";
  /** API key name; null for dashboard users. */
  key_name: string | null;
  /** The caller's X-Client-Name header. */
  client_name: string | null;
  ip: string | null;
  /** e.g. ["test"] for calls made from Try it. */
  tags: string[];
  /** Targeting attributes the call sent, normalized ("US", "US-CA"). */
  country: string | null;
  region: string | null;
  plan: string | null;
}

export type Count = { key: string | null; count: number };
/** `key` x variant counts: how each flag, country, plan... was split between the variants served. */
export type VariantSplit = { key: string; variant: string; count: number };
export interface Stats {
  total: number;
  kpis: {
    served: number;
    /** Every call, including unknown flags and wrong kinds. */
    calls: number;
    failed: number;
    subjects: number;
    flags: number;
    keys: number;
    ips: number;
    clients: number;
    countries: number;
    first_seen: string | null;
    last_seen: string | null;
  };
  /** The period of the same length just before this one; null without a start time. */
  previous: { calls: number; failed: number; subjects: number } | null;
  series: { t: string; variant: string; count: number }[];
  failed_series: { t: string; count: number }[];
  /** Weekday (0 = Sunday) and hour of day, UTC. */
  heatmap: { day: number; hour: number; count: number }[];
  by_outcome: Count[];
  by_variant: Count[];
  by_reason: Count[];
  by_flag: Count[];
  by_env: Count[];
  by_key: Count[];
  by_country: Count[];
  by_continent: Count[];
  by_region: Count[];
  by_plan: Count[];
  by_ip: Count[];
  by_attempt: Count[];
  by_version: Count[];
  by_client: Count[];
  flag_variants: VariantSplit[];
  country_variants: VariantSplit[];
  region_variants: VariantSplit[];
  plan_variants: VariantSplit[];
  env_variants: VariantSplit[];
}

export interface ChangeActivity {
  total: number;
  series: { t: string; count: number }[];
  by_action: Count[];
  by_actor: Count[];
  by_flag: Count[];
  by_env: Count[];
}

export interface UnknownFlagRow {
  flag: string;
  env: string;
  key_name: string;
  client_name: string | null;
  count: number;
  first_seen: string;
  last_seen: string;
  ips: string | null;
  test: boolean;
}

export interface AccessPage {
  total: number;
  rows: AccessRow[];
}

export interface QueryResult {
  columns: string[];
  rows: unknown[][];
  row_limit: number;
  more_rows: boolean;
  scanned: number;
  scan_limit: number;
  windowed: boolean;
}
/** One page from a list endpoint called with `per_page`. */
export interface Paged<T> {
  items: T[];
  total: number;
  page: number;
  per_page: number;
  pages: number;
}

export interface Plan {
  name: string;
  description: string;
  created_by?: string | null;
  /** Flag configs and segments that target it. */
  used_by: string[];
}

export interface FlagVersion {
  version: number;
  name: string | null;
  /** Who first saved this config, and when (in whichever environment). */
  created_by: string | null;
  created_at: string;
  /** Who last applied it to this environment, and when. */
  applied_by: string | null;
  applied_at: string;
  /** Other environments that have also been on this exact version. */
  also_in: string[];
  comments: number;
  current: boolean;
}
export interface VersionComment {
  id: number;
  author: string;
  body: string;
  created_at: string;
}
