/**
 * Additive S3 `health` block types (API.md §2.1 S3, P10-T.4).
 *
 * The store's `DiagnosticsPayload` owns the original S3 fields; the `health`
 * block is additive (API.md §1.6: clients ignore unknown fields), so it is
 * modelled as an optional intersection rather than a required field — a daemon
 * that predates the block still renders the screen unchanged.
 */
import type { DiagnosticsPayload } from '$lib/stores/useDaemonStore';

/** Plain-language collector health (API.md S3 `health.collector`). */
export interface CollectorHealth {
  state: string;
  attach_mode: string;
  summary: string;
  remediation: string[];
}

/** Plain-language permission diagnostics (API.md S3 `health.permissions`). */
export interface PermissionHealth {
  socket_peer_credential: string;
  rejected_connects: number;
  collector_privileges: string;
  summary: string;
  remediation: string[];
}

/** The additive `health` block of S3. */
export interface HealthReport {
  collector: CollectorHealth;
  permissions: PermissionHealth;
}

/** S3 payload plus the optional additive `health` block. */
export type DiagnosticsWithHealth = DiagnosticsPayload & { health?: HealthReport };

/** Read the additive `health` block, or `null` when the daemon omits it. */
export function readHealth(payload: DiagnosticsPayload | null): HealthReport | null {
  return (payload as DiagnosticsWithHealth | null)?.health ?? null;
}
