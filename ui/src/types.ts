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
}

type Count = { key: string | null; count: number };
export interface Stats {
  total: number;
  series: { t: string; variant: string; count: number }[];
  by_variant: Count[];
  by_reason: Count[];
  by_flag: Count[];
  by_env: Count[];
  by_key: Count[];
  by_client: Count[];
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
