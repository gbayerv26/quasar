import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import {
  Activity,
  AlertTriangle,
  Cable,
  ExternalLink,
  Gauge,
  Globe,
  Lock,
  Network,
  Plus,
  RefreshCw,
  RotateCcw,
  Shield,
  Sliders,
  Trash2,
  Wifi,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { NicProperty } from "../types/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  ElevateButton,
  EmptyState,
  Notice,
  PageHeader,
  Segmented,
  SettingRow,
  Switch,
} from "../components/ui";
import { fmtKbS } from "../lib/format";

export interface NetworkViewProps {
  arb: ArbiterApi;
  onInspectProcess: (pid: number) => void;
}

/** Detect standard Enabled/Disabled or On/Off 2-value NIC properties for Switch rendering. */
function binaryTogglePair(validValues: string[]): { onVal: string; offVal: string } | null {
  if (validValues.length !== 2) return null;
  const onRe = /^(enabled|enable|on|true|1)$/i;
  const offRe = /^(disabled|disable|off|false|0)$/i;
  const a = validValues[0].trim();
  const b = validValues[1].trim();
  if (onRe.test(a) && offRe.test(b)) return { onVal: validValues[0], offVal: validValues[1] };
  if (offRe.test(a) && onRe.test(b)) return { onVal: validValues[1], offVal: validValues[0] };
  return null;
}

export default function NetworkView(props: NetworkViewProps) {
  const [busyKey, setBusyKey] = createSignal<string | null>(null);
  const [confirmReset, setConfirmReset] = createSignal(false);
  const [qosName, setQosName] = createSignal("");
  const [qosApp, setQosApp] = createSignal("");
  const [qosDscp, setQosDscp] = createSignal<string>("46");

  onMount(() => {
    void props.arb.refreshNetwork();
  });

  const net = () => props.arb.snap()?.network;
  const tcp = () => props.arb.tcpStack();
  const nic = () => props.arb.nicAdvanced();
  const qos = () => props.arb.qosPolicies();
  const dns = () => props.arb.dnsResults();
  const elevated = () => !!props.arb.privilege()?.isElevated;

  const isWifiAdapter = createMemo(() => {
    const n = nic();
    if (!n) return false;
    return n.isWifi === true || (n.mediaType ?? "").toLowerCase().includes("wi-fi");
  });

  const adapterBadgeLabel = createMemo(() => {
    const n = nic();
    if (!n) return "Detecting Adapter...";
    const name = n.adapterName || "";
    if (isWifiAdapter()) {
      if (/wi-?fi\s*7|be200|be202/i.test(name)) return "Wi-Fi 7 Adapter Detected";
      if (/wi-?fi\s*6e|ax210|ax211|ax411|rz616/i.test(name)) return "Wi-Fi 6E Adapter Detected";
      if (/wi-?fi\s*6|ax200|ax201|ax1650/i.test(name)) return "Wi-Fi 6 Adapter Detected";
      return "Wi-Fi Adapter Detected";
    }
    if ((n.mediaType ?? "").toLowerCase().includes("ethernet")) return "Ethernet Adapter Detected";
    return "Network Adapter Detected";
  });

  const nicProperties = createMemo<NicProperty[]>(() => nic()?.properties ?? []);

  const dohBadge = createMemo(() => {
    const v4 = !!nic()?.dohEnabled;
    const v6 = !!nic()?.dohIpv6Enabled;
    if (v4 && v6) return { label: "DoH IPv4 + IPv6", tone: "ok" as const };
    if (v4) return { label: "DoH IPv4", tone: "ok" as const };
    if (v6) return { label: "DoH IPv6", tone: "info" as const };
    return { label: "Plain DNS", tone: "warn" as const };
  });

  const sortedDns = createMemo(() =>
    dns()
      .slice()
      .sort((a, b) => (a.medianMs ?? 9999) - (b.medianMs ?? 9999)),
  );

  const fastestDnsId = createMemo(() => {
    const first = sortedDns()[0];
    return first && first.medianMs != null ? first.id : null;
  });

  const runBusy = async (key: string, fn: () => Promise<unknown>) => {
    setBusyKey(key);
    try {
      await fn();
    } finally {
      setBusyKey(null);
    }
  };

  const congestionKey = createMemo(() => {
    const raw = (tcp()?.congestionProvider ?? "cubic").toLowerCase();
    if (raw.includes("bbr")) return "bbr2";
    if (raw.includes("ctcp")) return "ctcp";
    return "cubic";
  });

  const autoTuningKey = createMemo(() => {
    const raw = (tcp()?.autoTuning ?? "normal").toLowerCase();
    if (raw.includes("disable")) return "disabled";
    if (raw.includes("restrict")) return "highlyrestricted";
    return "normal";
  });

  const pacingKey = createMemo(() => {
    const raw = (tcp()?.pacing ?? "off").toLowerCase();
    if (raw === "off" || raw === "disabled" || raw === "unknown") return "off";
    return "initialwindow";
  });

  const throttlingDisabled = createMemo(() => {
    const idx = tcp()?.networkThrottlingIndex;
    return idx === 0xffffffff || idx === 4294967295;
  });

  const bloatTone = createMemo(() => {
    const g = (net()?.bufferbloatGrade ?? "").toUpperCase();
    if (g.startsWith("A") || g === "CRISP") return "ok" as const;
    if (g === "B" || g === "GOOD") return "info" as const;
    if (g === "C" || g === "ELEVATED") return "warn" as const;
    if (g === "D" || g === "F") return "danger" as const;
    return "neutral" as const;
  });

  const handleAddQos = async (e: SubmitEvent) => {
    e.preventDefault();
    const name = qosName().trim();
    const app = qosApp().trim();
    if (!name || !app) {
      props.arb.pushToast("info", "Policy name and app executable are required", "Example: VoiceCall + discord.exe");
      return;
    }
    await runBusy("qos-add", async () => {
      const res = await props.arb.addQosPolicy(name, app, Number(qosDscp()));
      if (res?.success) {
        setQosName("");
        setQosApp("");
      }
    });
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · Network & Latency Stack"
        title="Network, Dual-Stack DoH & Dynamic NIC Tuning"
        subtitle="Live DNS latency racing with dual-stack IPv4 + IPv6 Encrypted DoH, canonical Windows 11 TCP/BBR2 controls, adapter-aware Wi-Fi/Ethernet properties, and DSCP QoS."
        actions={
          <div class="flex items-center gap-2 flex-wrap">
            <Show when={!elevated()}>
              <ElevateButton onElevate={() => props.arb.requestElevation()} />
            </Show>
            <Button
              size="sm"
              loading={busyKey() === "flush"}
              onClick={() => void runBusy("flush", () => props.arb.flushDnsCache())}
            >
              <RefreshCw size={13} /> Flush DNS
            </Button>
            <Button size="sm" onClick={() => void props.arb.refreshNetwork()}>
              Refresh Stack
            </Button>
          </div>
        }
      />

      {/* 4 KPI Cards */}
      <div class="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
        <Card lift padding="md">
          <div class="flex items-center justify-between text-[12px] text-[var(--fg-muted)]">
            <span class="eyebrow">Live Throughput</span>
            <Activity size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 flex items-baseline gap-3">
            <span class="num text-[18px] font-semibold text-[var(--fg)]">
              ↓ {fmtKbS(net()?.rxKbS ?? 0)}
            </span>
            <span class="num text-[14px] text-[var(--fg-muted)]">
              ↑ {fmtKbS(net()?.txKbS ?? 0)}
            </span>
          </div>
          <div
            class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)] truncate"
            title={nic()?.adapterName || net()?.activeAdapter}
          >
            {nic()?.adapterName || net()?.activeAdapter || "Detecting adapter..."}
            <Show when={(net()?.linkSpeedMbps ?? 0) > 0}>
              {" "}· <span class="num">{net()!.linkSpeedMbps} Mbps</span>
            </Show>
          </div>
        </Card>

        <Card lift padding="md">
          <div class="flex items-center justify-between text-[12px] text-[var(--fg-muted)]">
            <span class="eyebrow">Latency & Bufferbloat</span>
            <Gauge size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 flex items-center gap-2.5">
            <span class="num text-[20px] font-semibold text-[var(--fg)]">
              {net()?.pingMs != null ? `${net()!.pingMs!.toFixed(1)} ms` : "Probe Off"}
            </span>
            <Badge tone={bloatTone()}>Grade {net()?.bufferbloatGrade || "-"}</Badge>
          </div>
          <div class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)]">
            Jitter: <span class="num">{net()?.jitterMs != null ? `${net()!.jitterMs!.toFixed(1)} ms` : "-"}</span>
          </div>
        </Card>

        <Card lift padding="md">
          <div class="flex items-center justify-between text-[12px] text-[var(--fg-muted)]">
            <span class="eyebrow">Active TCP Sockets</span>
            <Network size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 flex items-baseline gap-2">
            <span class="num text-[20px] font-semibold text-[var(--fg)]">{net()?.establishedSockets ?? 0}</span>
            <span class="text-[12px] text-[var(--fg-muted)]">
              established / <span class="num">{net()?.totalTcpSockets ?? 0}</span> total
            </span>
          </div>
          <div class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)]">
            Errors: <span class="num">{(net()?.rxErrors ?? 0) + (net()?.txErrors ?? 0)}</span> RX/TX
          </div>
        </Card>

        <Card lift padding="md">
          <div class="flex items-center justify-between text-[12px] text-[var(--fg-muted)]">
            <span class="eyebrow">Stack & Dual-Stack DoH</span>
            <Lock size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 flex items-center gap-1.5 flex-wrap">
            <Badge tone="accent">{(tcp()?.congestionProvider || "CUBIC").toUpperCase()}</Badge>
            <Badge tone={tcp()?.ecn?.toLowerCase() === "enabled" ? "ok" : "neutral"}>
              ECN {tcp()?.ecn || "Off"}
            </Badge>
            <Badge tone={dohBadge().tone} dot>
              {dohBadge().label}
            </Badge>
          </div>
          <div
            class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)] truncate num"
            title={(nic()?.activeDnsServers ?? []).join(", ") || "DHCP Automatic"}
          >
            DNS: {(nic()?.activeDnsServers ?? []).join(", ") || "DHCP Automatic"}
          </div>
        </Card>
      </div>

      {/* Live Multi-Provider DNS Speed Benchmark & Dual-Stack DoH */}
      <Card>
        <CardHeader
          icon={<Globe size={17} />}
          title="Live Multi-Provider DNS Speed Benchmark & Dual-Stack DoH"
          subtitle="Races live resolvers and applies native Windows 11 IPv4 + IPv6 DNS-over-HTTPS by numeric InterfaceIndex."
          action={
            <div class="flex items-center gap-2 flex-wrap">
              <Show when={!elevated()}>
                <ElevateButton onElevate={() => props.arb.requestElevation()} />
              </Show>
              <Button
                size="sm"
                loading={busyKey() === "dns-dhcp"}
                onClick={() => void runBusy("dns-dhcp", () => props.arb.setDnsDoh("dhcp"))}
              >
                <RotateCcw size={13} /> Revert DHCP
              </Button>
              <Button
                size="sm"
                variant="primary"
                loading={props.arb.dnsBusy()}
                onClick={() => void props.arb.benchmarkDns()}
              >
                <Zap size={13} /> Run Live DNS Race
              </Button>
            </div>
          }
        />

        <Show
          when={sortedDns().length > 0}
          fallback={
            <EmptyState
              icon={<Globe size={20} />}
              title="Ready to Benchmark Resolvers"
              description="Run a live DNS race across Cloudflare (1.1.1.1), Quad9 (9.9.9.9), Google (8.8.8.8), AdGuard, and your current DNS to find the lowest-latency dual-stack encrypted DoH provider."
              action={
                <Button
                  variant="primary"
                  size="sm"
                  loading={props.arb.dnsBusy()}
                  onClick={() => void props.arb.benchmarkDns()}
                >
                  <Zap size={13} /> Run Live DNS Race
                </Button>
              }
            />
          }
        >
          <div class="overflow-x-auto">
            <table class="w-full border-collapse text-[12.5px]">
              <thead class="bg-[var(--surface-2)] border-b border-[var(--border)] text-[11px] uppercase tracking-wider text-[var(--fg-subtle)]">
                <tr>
                  <th class="py-2 px-3 text-left">Provider</th>
                  <th class="py-2 px-3 text-left">Resolvers</th>
                  <th class="py-2 px-3 text-right">Median</th>
                  <th class="py-2 px-3 text-right">Jitter</th>
                  <th class="py-2 px-3 text-right">Loss</th>
                  <th class="py-2 px-3 text-right">Action</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-[var(--border)]">
                <For each={sortedDns()}>
                  {(row) => {
                    const isFastest = () => row.id === fastestDnsId();
                    return (
                      <tr class="hover:bg-[var(--surface-2-hover)] transition-colors">
                        <td class="py-2.5 px-3">
                          <div class="flex items-center gap-2">
                            <span class="font-medium text-[var(--fg)]">{row.name}</span>
                            <Show when={isFastest()}>
                              <Badge tone="ok" dot>Fastest</Badge>
                            </Show>
                            <Show when={row.recommended && !isFastest()}>
                              <Badge tone="accent">Recommended</Badge>
                            </Show>
                          </div>
                        </td>
                        <td class="py-2.5 px-3 num text-[12px] text-[var(--fg-muted)]">
                          {row.primaryIp}
                          <Show when={row.secondaryIp}> / {row.secondaryIp}</Show>
                        </td>
                        <td class="py-2.5 px-3 text-right num font-semibold text-[var(--fg)]">
                          {row.medianMs != null ? `${row.medianMs.toFixed(1)} ms` : "Timeout"}
                        </td>
                        <td class="py-2.5 px-3 text-right num text-[var(--fg-muted)]">
                          {row.jitterMs != null ? `${row.jitterMs.toFixed(1)} ms` : "-"}
                        </td>
                        <td class="py-2.5 px-3 text-right num text-[var(--fg-muted)]">
                          {row.lossPct.toFixed(0)}%
                        </td>
                        <td class="py-2.5 px-3 text-right">
                          <Show
                            when={row.id !== "current"}
                            fallback={<Badge tone="neutral">Active</Badge>}
                          >
                            <div class="inline-flex items-center justify-end gap-2">
                              <Show when={!elevated()}>
                                <ElevateButton
                                  label="Elevate"
                                  onElevate={() => props.arb.requestElevation()}
                                />
                              </Show>
                              <Button
                                size="sm"
                                variant={isFastest() ? "primary" : "default"}
                                loading={busyKey() === `dns-${row.id}`}
                                onClick={() => void runBusy(`dns-${row.id}`, () => props.arb.setDnsDoh(row.id))}
                              >
                                <Lock size={12} /> Apply Encrypted DoH
                              </Button>
                            </div>
                          </Show>
                        </td>
                      </tr>
                    );
                  }}
                </For>
              </tbody>
            </table>
          </div>
        </Show>
      </Card>

      {/* Windows 11 TCP Stack Controls */}
      <Card>
        <CardHeader
          icon={<Sliders size={17} />}
          title="Windows 11 TCP Stack Controls"
          subtitle="All TCP global and congestion settings are logged to the Decision Ledger and reversible to stock Windows defaults."
          action={
            <div class="flex items-center gap-2 flex-wrap">
              <Show when={!elevated()}>
                <ElevateButton onElevate={() => props.arb.requestElevation()} />
              </Show>
              <Show
                when={!confirmReset()}
                fallback={
                  <div class="flex items-center gap-2">
                    <Button size="sm" onClick={() => setConfirmReset(false)}>
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      loading={busyKey() === "reset-tcp"}
                      onClick={() =>
                        void runBusy("reset-tcp", async () => {
                          setConfirmReset(false);
                          await props.arb.resetTcpDefaults();
                        })
                      }
                    >
                      <AlertTriangle size={13} /> Confirm Reset
                    </Button>
                  </div>
                }
              >
                <Button size="sm" variant="danger" onClick={() => setConfirmReset(true)}>
                  <RotateCcw size={13} /> Reset Windows TCP Defaults
                </Button>
              </Show>
            </div>
          }
        />

        <div class="divide-y divide-[var(--border)]">
          <SettingRow
            label="TCP Congestion Control Provider"
            description="BBR2 improves throughput under jittery links; Quasar automatically pairs BBR2 with the Windows 11 Loopback Large MTU safety fix."
            control={
              <Segmented
                ariaLabel="TCP Congestion Provider"
                value={congestionKey()}
                options={[
                  { value: "cubic", label: "CUBIC" },
                  { value: "bbr2", label: "BBR2 (+ Loopback Fix)" },
                  { value: "ctcp", label: "CTCP" },
                ]}
                onChange={(v) => void runBusy("congestion", () => props.arb.setCongestionProvider(v))}
              />
            }
          />

          <SettingRow
            label="Explicit Congestion Notification (ECN)"
            description="Signals congestion before packet drops on compatible routers."
            control={
              <Segmented
                ariaLabel="ECN Capability"
                value={(tcp()?.ecn ?? "disabled").toLowerCase() === "enabled" ? "enabled" : "disabled"}
                options={[
                  { value: "enabled", label: "Enabled" },
                  { value: "disabled", label: "Disabled" },
                ]}
                onChange={(v) => void runBusy("ecn", () => props.arb.setTcpOption("ecn", v))}
              />
            }
          />

          <SettingRow
            label="Receive Window Auto-Tuning"
            description="Windows dynamically sizes TCP receive buffers; Normal is recommended for high-speed broadband."
            control={
              <Segmented
                ariaLabel="Receive Window Auto-Tuning"
                value={autoTuningKey()}
                options={[
                  { value: "normal", label: "Normal" },
                  { value: "highlyrestricted", label: "Restricted" },
                  { value: "disabled", label: "Disabled" },
                ]}
                onChange={(v) => void runBusy("autotuninglevel", () => props.arb.setTcpOption("autotuninglevel", v))}
              />
            }
          />

          <SettingRow
            label="TCP Packet Pacing"
            description="Paces outbound initial-window bursts across queues to curb micro-bufferbloat."
            control={
              <Segmented
                ariaLabel="TCP Pacing Profile"
                value={pacingKey()}
                options={[
                  { value: "initialwindow", label: "Initial Window" },
                  { value: "off", label: "Off" },
                ]}
                onChange={(v) => void runBusy("pacingprofile", () => props.arb.setTcpOption("pacingprofile", v))}
              />
            }
          />

          <SettingRow
            label="Disable MMCSS Network Throttling"
            description="Sets NetworkThrottlingIndex to 0xFFFFFFFF to prevent multimedia packet rate capping."
            control={
              <Switch
                label="Disable MMCSS Network Throttling"
                checked={throttlingDisabled()}
                disabled={busyKey() === "mmcss"}
                onChange={(v) => void runBusy("mmcss", () => props.arb.setNetworkThrottling(v))}
              />
            }
          />
        </div>
      </Card>

      {/* Dynamic Wi-Fi / Ethernet Adapter Properties */}
      <Card>
        <CardHeader
          icon={isWifiAdapter() ? <Wifi size={17} /> : <Cable size={17} />}
          title="Dynamic NIC Hardware Properties"
          subtitle={
            nic()?.adapterName
              ? `Live driver properties queried from ${nic()!.adapterName}${nic()?.interfaceIndex != null ? ` (IfIndex ${nic()!.interfaceIndex})` : ""}. Only supported settings are displayed.`
              : "Querying live active adapter advanced properties..."
          }
          action={
            <div class="flex items-center gap-2 flex-wrap">
              <Badge tone={isWifiAdapter() ? "info" : "accent"} dot>
                {adapterBadgeLabel()}
              </Badge>
              <Show when={nic()?.rssEnabled !== null && nic()?.rssEnabled !== undefined}>
                <Badge tone={nic()?.rssEnabled ? "ok" : "neutral"}>
                  RSS {nic()?.rssEnabled ? "On" : "Off"}
                </Badge>
              </Show>
              <Show when={!elevated()}>
                <ElevateButton onElevate={() => props.arb.requestElevation()} />
              </Show>
            </div>
          }
        />

        <Show
          when={nicProperties().length > 0}
          fallback={
            <Notice tone="neutral">
              {nic()
                ? `No curated latency or throughput advanced properties were reported by ${nic()!.adapterName}.`
                : "Discovering live adapter properties..."}
            </Notice>
          }
        >
          <div class="divide-y divide-[var(--border)]">
            <For each={nicProperties()}>
              {(prop) => {
                const binary = () => binaryTogglePair(prop.validValues);
                const useSegmented = () =>
                  !binary() &&
                  prop.validValues.length >= 2 &&
                  prop.validValues.length <= 3 &&
                  prop.validValues.every((v) => v.length <= 16);
                const currentDisplay = () => prop.currentDisplayValue || prop.currentValue;
                const isBusy = () => busyKey() === `nic-${prop.registryKeyword}`;

                return (
                  <SettingRow
                    label={prop.displayName}
                    description={prop.explanation}
                    badge={
                      <span class="kbd text-[10px] opacity-80">{prop.registryKeyword}</span>
                    }
                    control={
                      <Show
                        when={binary()}
                        fallback={
                          <Show
                            when={useSegmented()}
                            fallback={
                              <select
                                aria-label={prop.displayName}
                                value={currentDisplay()}
                                disabled={isBusy()}
                                onChange={(e) => {
                                  const nextVal = e.currentTarget.value;
                                  void runBusy(`nic-${prop.registryKeyword}`, () =>
                                    props.arb.setNicProperty(prop.registryKeyword, nextVal),
                                  );
                                }}
                                class="input h-8 text-[12.5px] min-w-[175px] max-w-[240px]"
                              >
                                <For each={prop.validValues}>
                                  {(val) => <option value={val}>{val}</option>}
                                </For>
                              </select>
                            }
                          >
                            <Segmented
                              ariaLabel={prop.displayName}
                              value={currentDisplay()}
                              options={prop.validValues.map((v) => ({ value: v, label: v, disabled: isBusy() }))}
                              onChange={(nextVal) =>
                                void runBusy(`nic-${prop.registryKeyword}`, () =>
                                  props.arb.setNicProperty(prop.registryKeyword, nextVal),
                                )
                              }
                            />
                          </Show>
                        }
                      >
                        {(pair) => {
                          const checked = () =>
                            currentDisplay().trim().toLowerCase() === pair().onVal.trim().toLowerCase() ||
                            prop.currentValue.trim().toLowerCase() === pair().onVal.trim().toLowerCase();
                          return (
                            <Switch
                              label={prop.displayName}
                              checked={checked()}
                              disabled={isBusy()}
                              onChange={(on) => {
                                const nextVal = on ? pair().onVal : pair().offVal;
                                void runBusy(`nic-${prop.registryKeyword}`, () =>
                                  props.arb.setNicProperty(prop.registryKeyword, nextVal),
                                );
                              }}
                            />
                          );
                        }}
                      </Show>
                    }
                  />
                );
              }}
            </For>
          </div>
        </Show>
      </Card>

      {/* Per-App QoS DSCP + Active Process Sockets */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <Card class="lg:col-span-6 flex flex-col gap-4">
          <CardHeader
            icon={<Shield size={17} />}
            title="Per-App QoS DSCP Prioritizer"
            subtitle="Marks latency-critical traffic with Expedited Forwarding (DSCP 46) or Assured Forwarding (DSCP 34)."
            action={
              <Show when={!elevated()}>
                <ElevateButton onElevate={() => props.arb.requestElevation()} />
              </Show>
            }
          />

          <form onSubmit={(e) => void handleAddQos(e)} class="glass-well p-3 grid grid-cols-1 sm:grid-cols-12 gap-2">
            <input
              type="text"
              value={qosName()}
              onInput={(e) => setQosName(e.currentTarget.value)}
              placeholder="Policy name (e.g. Quasar-Voice)"
              aria-label="QoS Policy Name"
              class="input sm:col-span-4 h-8 text-[12.5px]"
            />
            <input
              type="text"
              value={qosApp()}
              onInput={(e) => setQosApp(e.currentTarget.value)}
              placeholder="App exe (e.g. discord.exe)"
              aria-label="Application executable"
              class="input sm:col-span-4 h-8 text-[12.5px]"
            />
            <select
              value={qosDscp()}
              onChange={(e) => setQosDscp(e.currentTarget.value)}
              aria-label="DSCP Value"
              class="input sm:col-span-2 h-8 text-[12px] px-2"
            >
              <option value="46">46 EF</option>
              <option value="34">34 AF41</option>
            </select>
            <Button type="submit" size="sm" variant="primary" class="sm:col-span-2 h-8" loading={busyKey() === "qos-add"}>
              <Plus size={13} /> Add
            </Button>
          </form>

          <Show
            when={qos().length > 0}
            fallback={
              <Notice tone="neutral">
                No Windows QoS DSCP policies configured yet. Add an executable above to prioritize voice, streaming, or
                real-time workloads.
              </Notice>
            }
          >
            <div class="divide-y divide-[var(--border)]">
              <For each={qos()}>
                {(pol) => (
                  <div class="py-2.5 flex items-center justify-between gap-3">
                    <div class="min-w-0">
                      <div class="text-[13px] font-medium text-[var(--fg)] truncate">{pol.name}</div>
                      <div class="num text-[11.5px] text-[var(--fg-muted)] truncate">{pol.appName}</div>
                    </div>
                    <div class="flex items-center gap-2 shrink-0">
                      <Badge tone={pol.dscpValue === 46 ? "accent" : "info"}>
                        DSCP {pol.dscpValue} {pol.dscpValue === 46 ? "EF" : pol.dscpValue === 34 ? "AF41" : ""}
                      </Badge>
                      <Button
                        size="sm"
                        variant="ghost"
                        loading={busyKey() === `qos-del-${pol.name}`}
                        onClick={() => void runBusy(`qos-del-${pol.name}`, () => props.arb.removeQosPolicy(pol.name))}
                      >
                        <Trash2 size={13} />
                      </Button>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </Card>

        <Card padding="none" class="lg:col-span-6 overflow-hidden flex flex-col">
          <div class="p-4 border-b border-[var(--border)]">
            <h3 class="text-[14px] font-semibold text-[var(--fg)]">Active Process TCP Sockets</h3>
            <p class="text-[12px] text-[var(--fg-muted)]">
              Top networked executables by socket count. Click any row to inspect or prioritize its process.
            </p>
          </div>
          <div class="overflow-x-auto flex-1">
            <Show
              when={(net()?.topProcesses.length ?? 0) > 0}
              fallback={
                <EmptyState
                  icon={<Network size={18} />}
                  title="No Active Process Sockets"
                  description="Active TCP connections per executable will appear here automatically."
                />
              }
            >
              <table class="w-full border-collapse text-[12.5px]">
                <thead class="bg-[var(--surface-2)] border-b border-[var(--border)] text-[11px] uppercase tracking-wider text-[var(--fg-subtle)]">
                  <tr>
                    <th class="py-2 px-3 text-left">Process</th>
                    <th class="py-2 px-3 text-right">Estab.</th>
                    <th class="py-2 px-3 text-right">Listen</th>
                    <th class="py-2 px-3 text-right">Total</th>
                    <th class="py-2 px-3 text-right">Inspect</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-[var(--border)]">
                  <For each={net()?.topProcesses ?? []}>
                    {(p) => (
                      <tr
                        class="hover:bg-[var(--surface-2-hover)] cursor-pointer transition-colors"
                        onClick={() => props.onInspectProcess(p.pid)}
                      >
                        <td class="py-2 px-3">
                          <div class="font-medium text-[var(--fg)] truncate max-w-[160px]">{p.name}</div>
                          <div class="num text-[11px] text-[var(--fg-subtle)]">PID {p.pid}</div>
                        </td>
                        <td class="py-2 px-3 text-right num font-semibold text-[var(--fg)]">{p.established}</td>
                        <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">{p.listening}</td>
                        <td class="py-2 px-3 text-right num text-[var(--fg)]">{p.totalSockets}</td>
                        <td class="py-2 px-3 text-right">
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={(e) => {
                              e.stopPropagation();
                              props.onInspectProcess(p.pid);
                            }}
                          >
                            <ExternalLink size={12} />
                          </Button>
                        </td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </Show>
          </div>
        </Card>
      </div>
    </div>
  );
}
