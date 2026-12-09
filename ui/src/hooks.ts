import { keepPreviousData, useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { get } from "./api";
import type { ApprovalRequest, CountryGroup, EnvInfo, Flag, FlagDetail, JsonSchemaDoc, Paged, Plan, Region, Segment, Tag } from "./types";

export const useNamespaces = () => useQuery({ queryKey: ["namespaces"], queryFn: () => get<string[]>("/v1/namespaces") });
export const useEnvironments = () => useQuery({ queryKey: ["environments"], queryFn: () => get<string[]>("/v1/environments") });
/** The pipeline: environments in promotion order, with colour and approval policy. */
export const useEnvDetails = () => useQuery({ queryKey: ["env-details"], queryFn: () => get<EnvInfo[]>("/v1/environments/details") });
/** Most used first. */
export const useSchemas = () => useQuery({ queryKey: ["schemas"], queryFn: () => get<JsonSchemaDoc[]>("/v1/schemas") });
export const useSegments = (ns: string) => useQuery({ queryKey: ["segments", ns], queryFn: () => get<Segment[]>(`/v1/namespaces/${ns}/segments`) });
export const useCountryGroups = () => useQuery({ queryKey: ["country-groups"], queryFn: () => get<CountryGroup[]>("/v1/geo/groups") });
export const usePlans = () => useQuery({ queryKey: ["plans"], queryFn: () => get<Plan[]>("/v1/plans") });
export const useRegions = () => useQuery({ queryKey: ["regions"], queryFn: () => get<Region[]>("/v1/geo/regions") });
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
type Params = Record<string, string | number | boolean | null | undefined>;
const query = (p: Params) => {
  const u = new URLSearchParams();
  for (const [k, v] of Object.entries(p)) if (v !== undefined && v !== null && v !== "" && v !== false) u.set(k, String(v));
  return u.toString();
};
/**
 * One numbered page of a server-filtered list. Filters, sorting and the page cut all happen on the server;
 * changing any filter returns to page 1. `key` is the first query-key segment, so `invalidateQueries({ queryKey: [key] })` refreshes it.
 */
export function usePaged<T>(key: string | unknown[], path: string, params: Params, opts: { perPage?: number; refetchMs?: number; enabled?: boolean } = {}) {
  const perPage = opts.perPage ?? 25;
  const sig = JSON.stringify(params);
  const [st, setSt] = useState({ sig, page: 1 });
  const page = st.sig === sig ? st.page : 1;
  const q = useQuery({
    queryKey: [...(Array.isArray(key) ? key : [key]), path, sig, page, perPage],
    queryFn: () => get<Paged<T>>(`${path}?${query({ ...params, page, per_page: perPage })}`),
    placeholderData: keepPreviousData,
    refetchInterval: opts.refetchMs,
    enabled: opts.enabled,
  });
  return { ...q, page, perPage, setPage: (p: number) => setSt({ sig, page: p }) };
}
/** Pages that append as you scroll (grid views). Same server-side filtering as usePaged. */
export function useInfinitePaged<T>(key: string | unknown[], path: string, params: Params, opts: { perPage?: number; enabled?: boolean } = {}) {
  const perPage = opts.perPage ?? 24;
  const q = useInfiniteQuery({
    queryKey: [...(Array.isArray(key) ? key : [key]), path, "infinite", JSON.stringify(params), perPage],
    queryFn: ({ pageParam }) => get<Paged<T>>(`${path}?${query({ ...params, page: pageParam, per_page: perPage })}`),
    initialPageParam: 1,
    placeholderData: keepPreviousData,
    getNextPageParam: (last) => (last.page < last.pages ? last.page + 1 : undefined),
    enabled: opts.enabled,
  });
  return { ...q, items: q.data?.pages.flatMap((p) => p.items) ?? [], total: q.data?.pages[0]?.total ?? 0 };
}
