import { useQuery } from "@tanstack/react-query";
import { get } from "./api";
import type { ApprovalRequest, EnvInfo, Flag, FlagDetail, JsonSchemaDoc, Tag } from "./types";

export const useNamespaces = () => useQuery({ queryKey: ["namespaces"], queryFn: () => get<string[]>("/v1/namespaces") });
export const useEnvironments = () => useQuery({ queryKey: ["environments"], queryFn: () => get<string[]>("/v1/environments") });
/** The pipeline: environments in promotion order, with colour and approval policy. */
export const useEnvDetails = () => useQuery({ queryKey: ["env-details"], queryFn: () => get<EnvInfo[]>("/v1/environments/details") });
/** Most used first. */
export const useSchemas = () => useQuery({ queryKey: ["schemas"], queryFn: () => get<JsonSchemaDoc[]>("/v1/schemas") });
export const useTags = () => useQuery({ queryKey: ["tags"], queryFn: () => get<Tag[]>("/v1/tags") });
export const useFlags = (ns: string) =>
  useQuery({ queryKey: ["flags", ns], queryFn: () => get<Flag[]>(`/v1/namespaces/${ns}/flags`), enabled: !!ns });
export const useFlag = (ns: string, key: string) =>
  useQuery({ queryKey: ["flag", ns, key], queryFn: () => get<FlagDetail>(`/v1/namespaces/${ns}/flags/${key}`) });
export const useApprovals = (status: string, refetchMs?: number) =>
  useQuery({
    queryKey: ["approvals", status],
    queryFn: () => get<ApprovalRequest[]>(`/v1/approvals${status && status !== "all" ? `?status=${status}` : ""}`),
    refetchInterval: refetchMs,
  });
