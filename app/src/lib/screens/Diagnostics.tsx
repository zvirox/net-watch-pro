import React, { useEffect, useState } from 'react';
import { AlertTriangle, Copy, RefreshCw, ShieldAlert } from 'lucide-react';
import { LinearButton, LinearCard, StatusPill } from '$lib/components/linear';
import { useDaemonStore } from '$lib/stores/useDaemonStore';
import { readHealth } from '$lib/api/diagnostics';
import { formatBytes, formatDateTime } from '$lib/utils/format';

const TABS = ['Health', 'How numbers are measured'] as const;
type Tab = (typeof TABS)[number];

/** One plain-language step list (renders nothing when empty). */
const StepList: React.FC<{ steps: string[]; tone?: 'neutral' | 'warn' }> = ({
    steps,
    tone = 'neutral',
}) => {
    if (steps.length === 0) return null;
    return (
        <ul
            className={`mt-2 space-y-1.5 text-xs ${
                tone === 'warn' ? 'text-[var(--amber)]' : 'text-[var(--text-secondary)]'
            }`}
        >
            {steps.map((step) => (
                <li key={step} className="flex gap-2">
                    <span aria-hidden="true" className="text-[var(--text-faint)] shrink-0">
                        &bull;
                    </span>
                    <span>{step}</span>
                </li>
            ))}
        </ul>
    );
};

/** A labelled fact row used inside the attribution guide. */
const GuideRow: React.FC<{ label: string; children: React.ReactNode }> = ({
    label,
    children,
}) => (
    <div className="py-3 flex flex-col gap-1 text-xs border-b border-[var(--border)] last:border-0">
        <span className="font-medium text-[var(--text)]">{label}</span>
        <span className="text-[var(--text-secondary)] leading-relaxed">{children}</span>
    </div>
);

export const Diagnostics: React.FC = () => {
    const {
        diagnostics,
        diagnosticsLoading,
        diagnosticsError,
        ebpf,
        daemon,
        connection,
        refreshDiagnostics,
        triggerEnableMonitoring,
        enablingMonitoring,
    } = useDaemonStore();

    const [copied, setCopied] = useState(false);
    const [tab, setTab] = useState<Tab>('Health');

    useEffect(() => {
        void refreshDiagnostics();
    }, [refreshDiagnostics]);

    const health = readHealth(diagnostics);

    const mapCheckStatus = (result: 'pass' | 'fail' | 'skip') => {
        if (result === 'pass') return 'online' as const;
        if (result === 'fail') return 'alert' as const;
        return 'idle' as const;
    };

    const mapHealthStatus = (value: string) => {
        if (value === 'attached' || value === 'ok' || value === 'enforcing') {
            return 'online' as const;
        }
        if (value === 'failed' || value === 'unsupported' || value === 'missing') {
            return 'alert' as const;
        }
        return 'idle' as const;
    };

    const handleCopyReport = async () => {
        const payload = {
            generated_at: new Date().toISOString(),
            connection,
            daemon,
            ebpf,
            diagnostics,
        };
        try {
            await navigator.clipboard.writeText(JSON.stringify(payload, null, 2));
            setCopied(true);
            window.setTimeout(() => setCopied(false), 2000);
        } catch {
            // Clipboard blocked in restricted context
        }
    };

    return (
        <div className="space-y-4 max-w-4xl">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h1 className="text-base font-semibold text-[var(--text)]">
                        System Diagnostics
                    </h1>
                    <p className="text-xs text-[var(--text-muted)]">
                        Health checks, Unix socket peer-credential stats, and daemon event log
                    </p>
                </div>

                <div className="flex items-center gap-2">
                    <LinearButton
                        variant="secondary"
                        size="sm"
                        onClick={() => void handleCopyReport()}
                    >
                        <Copy className="size-3.5" aria-hidden="true" />
                        <span>{copied ? 'Copied' : 'Copy report'}</span>
                    </LinearButton>
                    <LinearButton
                        variant="secondary"
                        size="sm"
                        onClick={() => void refreshDiagnostics()}
                        disabled={diagnosticsLoading}
                    >
                        <RefreshCw className="size-3.5" aria-hidden="true" />
                        <span>Refresh</span>
                    </LinearButton>
                    <LinearButton
                        variant="primary"
                        size="sm"
                        onClick={() => void triggerEnableMonitoring()}
                        disabled={enablingMonitoring}
                    >
                        <span>{enablingMonitoring ? 'Authorizing...' : 'Restart daemon'}</span>
                    </LinearButton>
                </div>
            </div>

            {/* Section Tabs (DESIGN.md §8.6 tablist pattern) */}
            <div
                className="flex flex-wrap items-center gap-4 border-b border-[var(--border)]"
                role="tablist"
            >
                {TABS.map((t) => (
                    <button
                        key={t}
                        type="button"
                        role="tab"
                        aria-selected={tab === t}
                        onClick={() => setTab(t)}
                        className={`pb-2.5 text-[13px] font-medium border-b-2 transition-colors duration-150 cursor-pointer ${
                            tab === t
                                ? 'border-[var(--primary-text)] text-[var(--text)]'
                                : 'border-transparent text-[var(--text-muted)] hover:text-[var(--text-secondary)]'
                        }`}
                    >
                        {t}
                    </button>
                ))}
            </div>

            {diagnosticsError && (
                <LinearCard
                    level={1}
                    className="p-4 border-[var(--red)] bg-[var(--chip-red)] flex items-center gap-2 text-xs text-[var(--red-text)]"
                    role="alert"
                >
                    <ShieldAlert className="size-4 shrink-0" aria-hidden="true" />
                    <span>{diagnosticsError}</span>
                </LinearCard>
            )}

            {tab === 'Health' && (
                <>
                    {/* Monitoring health (P10-T.4): collector + permissions in plain language */}
                    {health && (
                        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
                            <LinearCard level={1} className="p-5">
                                <div className="flex items-start justify-between gap-3">
                                    <h2 className="text-sm font-semibold text-[var(--text)]">
                                        Collector
                                    </h2>
                                    <StatusPill
                                        label={health.collector.state}
                                        status={mapHealthStatus(health.collector.state)}
                                    />
                                </div>
                                <p className="mt-2 text-xs text-[var(--text-secondary)] leading-relaxed">
                                    {health.collector.summary}
                                </p>
                                <div className="mt-3 text-xs text-[var(--text-muted)]">
                                    Attach mode:{' '}
                                    <span className="font-mono text-[var(--text-secondary)]">
                                        {health.collector.attach_mode}
                                    </span>
                                </div>
                                <StepList steps={health.collector.remediation} tone="warn" />
                            </LinearCard>

                            <LinearCard level={1} className="p-5">
                                <div className="flex items-start justify-between gap-3">
                                    <h2 className="text-sm font-semibold text-[var(--text)]">
                                        Permissions
                                    </h2>
                                    <StatusPill
                                        label={health.permissions.collector_privileges}
                                        status={mapHealthStatus(
                                            health.permissions.collector_privileges,
                                        )}
                                    />
                                </div>
                                <p className="mt-2 text-xs text-[var(--text-secondary)] leading-relaxed">
                                    {health.permissions.summary}
                                </p>
                                <div className="mt-3 text-xs text-[var(--text-muted)]">
                                    Socket check:{' '}
                                    <span className="font-mono text-[var(--text-secondary)]">
                                        {health.permissions.socket_peer_credential}
                                    </span>
                                    {' · '}
                                    Rejected connects:{' '}
                                    <span className="tabular-nums text-[var(--text-secondary)]">
                                        {health.permissions.rejected_connects}
                                    </span>
                                </div>
                                <StepList steps={health.permissions.remediation} tone="warn" />
                            </LinearCard>
                        </div>
                    )}

                    {/* Health Checks */}
                    <LinearCard level={1} className="p-5">
                        <h2 className="text-sm font-semibold text-[var(--text)] mb-3">
                            Health Checks
                        </h2>
                        <div className="divide-y divide-[var(--border)]">
                            {(diagnostics?.checks ?? []).map((chk) => (
                                <div
                                    key={chk.name}
                                    className="py-3 flex flex-wrap items-center justify-between gap-3 text-xs"
                                >
                                    <div className="space-y-0.5">
                                        <div className="font-medium text-[var(--text)]">
                                            {chk.name}
                                        </div>
                                        {chk.detail && (
                                            <div className="text-[var(--text-muted)]">
                                                {chk.detail}
                                            </div>
                                        )}
                                    </div>
                                    <StatusPill
                                        label={chk.result === 'skip' ? '— skip' : chk.result}
                                        status={mapCheckStatus(chk.result)}
                                    />
                                </div>
                            ))}
                        </div>
                    </LinearCard>

                    {/* Storage & Auth Counters */}
                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
                        <LinearCard level={1} className="p-5">
                            <div className="text-xs uppercase tracking-wider text-[var(--text-muted)]">
                                Database size
                            </div>
                            <div className="mt-2 text-xl font-semibold text-[var(--text)] tabular-nums">
                                {formatBytes(diagnostics?.data.db_size_bytes ?? 0)}
                            </div>
                        </LinearCard>

                        <LinearCard level={1} className="p-5">
                            <div className="text-xs uppercase tracking-wider text-[var(--text-muted)]">
                                Retention window
                            </div>
                            <div className="mt-2 text-xl font-semibold text-[var(--text)] tabular-nums">
                                {diagnostics?.data.retention_days ?? 90} days
                            </div>
                        </LinearCard>

                        <LinearCard level={1} className="p-5">
                            <div className="text-xs uppercase tracking-wider text-[var(--text-muted)]">
                                Rejected UID connects
                            </div>
                            <div className="mt-2 text-xl font-semibold text-[var(--text)] tabular-nums">
                                {diagnostics?.rejected_connections.count ?? 0}
                            </div>
                            {diagnostics?.rejected_connections.last_rejected_uid !== null &&
                                diagnostics?.rejected_connections.last_rejected_uid !==
                                    undefined && (
                                    <div className="mt-1 text-xs text-[var(--text-muted)]">
                                        Last UID:{' '}
                                        {diagnostics.rejected_connections.last_rejected_uid}
                                    </div>
                                )}
                        </LinearCard>
                    </div>

                    {/* Event Journal (Monospace reserved strictly for logs per Plan §1) */}
                    <LinearCard level={1} className="p-5">
                        <h2 className="text-sm font-semibold text-[var(--text)] mb-3">
                            Daemon Event Log
                        </h2>
                        <div className="rounded-md border border-[var(--border)] bg-[var(--bg-app)] p-3 font-mono text-xs space-y-2 max-h-72 overflow-y-auto">
                            {(diagnostics?.journal_excerpt ?? []).length === 0 ? (
                                <div className="text-[var(--text-muted)]">
                                    No daemon events recorded.
                                </div>
                            ) : (
                                (diagnostics?.journal_excerpt ?? []).map((ev, idx) => (
                                    <div
                                        key={`${ev.code}-${String(idx)}`}
                                        className="flex flex-wrap items-baseline gap-2.5 border-b border-[var(--border)] last:border-0 pb-1.5 last:pb-0"
                                    >
                                        <span className="text-[var(--text-faint)] tabular-nums shrink-0">
                                            {formatDateTime(ev.occurred_at)}
                                        </span>
                                        <span
                                            className={`px-1.5 py-0.5 rounded text-[11px] uppercase shrink-0 ${
                                                ev.level === 'error'
                                                    ? 'bg-[var(--chip-red)] text-[var(--red-text)]'
                                                    : ev.level === 'warn'
                                                      ? 'bg-[var(--bg-surface-2)] text-[var(--amber)] border border-[var(--border)]'
                                                      : 'bg-[var(--chip-sky)] text-[var(--sky-text)]'
                                            }`}
                                        >
                                            {ev.level}
                                        </span>
                                        <span className="text-[var(--primary-text)] shrink-0">
                                            {ev.code}
                                        </span>
                                        <span className="text-[var(--text-secondary)]">
                                            {ev.message}
                                        </span>
                                    </div>
                                ))
                            )}
                        </div>
                    </LinearCard>
                </>
            )}

            {tab === 'How numbers are measured' && (
                <>
                    {/* P10-T.1 / D9: the measured upload attribution gap, stated openly */}
                    <LinearCard
                        level={1}
                        className="p-4 border-[var(--amber)] bg-[var(--bg-surface-2)] flex items-start gap-2.5"
                        role="note"
                    >
                        <AlertTriangle
                            className="size-4 text-[var(--amber)] shrink-0 mt-0.5"
                            aria-hidden="true"
                        />
                        <div className="space-y-1">
                            <div className="text-xs font-medium text-[var(--text)]">
                                Known upload accounting gap
                            </div>
                            <p className="text-xs text-[var(--text-secondary)] leading-relaxed">
                                Upload bytes are counted per socket buffer before the kernel
                                segments them for the NIC, so they read lower than the interface
                                counter: measured at 57&ndash;66% of the NIC upload total, about
                                42 bytes per packet short. Download accounting measured
                                95.8&ndash;97% of the NIC total. Per-app upload figures are
                                therefore a floor, not the billed amount; the headline total always
                                comes from the interface counters.
                            </p>
                        </div>
                    </LinearCard>

                    <LinearCard level={1} className="p-5">
                        <h2 className="text-sm font-semibold text-[var(--text)]">
                            How Net Watch Pro counts your traffic
                        </h2>
                        <div className="mt-2 divide-y divide-[var(--border)]">
                            <GuideRow label="Where the numbers come from">
                                The headline total is read from the kernel interface counters in{' '}
                                <span className="font-mono">/sys/class/net/*/statistics</span>{' '}
                                every 15 seconds. Per-app figures are attributions of that total,
                                collected by eBPF programs attached to the cgroup v2 root
                                (<span className="font-mono">cgroup_skb</span> ingress and egress).
                                Bytes are counted at layer 3, per socket buffer.
                            </GuideRow>
                            <GuideRow label="Which app a byte belongs to">
                                Each counted packet is attributed to the cgroup of the socket that
                                sent or received it &mdash; never to whichever process happened to
                                be running at interrupt time. That is why an app and its helper
                                (for example a downloader and its engine) correctly share one row.
                            </GuideRow>
                            <GuideRow label="Loopback and excluded interfaces">
                                Traffic on{' '}
                                <span className="font-mono">lo</span> is skipped by interface
                                index, so local-only traffic never inflates your usage. Interfaces
                                you mark as excluded are never written into the interface totals at
                                all, and the Dashboard shows them separately.
                            </GuideRow>
                            <GuideRow label="Why your router or ISP will differ">
                                The interface counters include everything the NIC carried:
                                Ethernet, IP and TCP/UDP headers on every wire packet, retransmits,
                                ARP and other non-IP frames. The per-app collector sees socket
                                buffers instead, which is why the sum of the apps is always less
                                than the interface total. The remainder is shown explicitly as{' '}
                                <span className="font-medium text-[var(--text)]">
                                    Unattributed / system
                                </span>{' '}
                                rather than being spread across apps.
                            </GuideRow>
                            <GuideRow label="IPv4 and IPv6">
                                Individual connections are listed for IPv4. IPv6 bytes are counted
                                in the per-app totals but are not listed per connection, so an
                                IPv6-only download appears in the app&rsquo;s total without a row
                                in Live or History.
                            </GuideRow>
                            <GuideRow label="Attribution confidence">
                                Every app row carries a confidence value.{' '}
                                <span className="font-medium text-[var(--text)]">Exact</span> means
                                the cgroup identity resolved to a known application;{' '}
                                <span className="font-medium text-[var(--text)]">heuristic</span>{' '}
                                means the name came from a fallback match;{' '}
                                <span className="font-medium text-[var(--text)]">unknown</span>{' '}
                                means the bytes could not be tied to an app at all. Process IDs are
                                best effort and render as &ldquo;&mdash;&rdquo; when unknown.
                            </GuideRow>
                            <GuideRow label="What is never measured">
                                Net Watch Pro does not inspect packet payloads, does not observe
                                DNS, and does not send probes or telemetry of any kind. It is
                                read-only: it counts traffic and never blocks, throttles or alters
                                it.
                            </GuideRow>
                        </div>
                    </LinearCard>
                </>
            )}
        </div>
    );
};
