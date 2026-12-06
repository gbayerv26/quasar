import { For, Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import {
  AlertTriangle,
  Bookmark,
  CheckCircle2,
  Download,
  Edit3,
  FileCode2,
  Plus,
  RotateCcw,
  ScrollText,
  Search,
  Trash2,
  Upload,
  X,
  XCircle,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { ProcessRule } from "../types/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  Chip,
  EmptyState,
  PageHeader,
  Slider,
  Switch,
} from "../components/ui";
import { downloadText, fmtAgo, fmtTime } from "../lib/format";

export interface RulesLedgerViewProps {
  arb: ArbiterApi;
}

const DEFAULT_RULE_DRAFT = (): ProcessRule => ({
  id: "",
  processPattern: "",
  enabled: true,
  priority: null,
  ecoQos: null,
  ioPriority: null,
  memoryPriority: null,
  cpuSetPreset: null,
  customCpuSetIds: null,
  cpuCapPct: null,
  excludeProbalance: false,
  excludeSmartTrim: false,
  notes: "",
});

export default function RulesLedgerView(props: RulesLedgerViewProps) {
  const [modalOpen, setModalOpen] = createSignal(false);
  const [draft, setDraft] = createSignal<ProcessRule>(DEFAULT_RULE_DRAFT());
  const [savingRule, setSavingRule] = createSignal(false);
  const [confirmDeleteId, setConfirmDeleteId] = createSignal<string | null>(null);
  const [confirmClearLedger, setConfirmClearLedger] = createSignal(false);

  const [ledgerFilter, setLedgerFilter] = createSignal<string>("All");
  const [ledgerSearch, setLedgerSearch] = createSignal("");
  const [undoingId, setUndoingId] = createSignal<number | null>(null);

  let patternInputRef: HTMLInputElement | undefined;
  let importInputRef: HTMLInputElement | undefined;

  const rules = () => props.arb.config()?.rules ?? [];
  const ledger = () => props.arb.ledger();

  // Focus-managed modal + Escape key closes cleanly.
  createEffect(() => {
    if (!modalOpen()) return;
    queueMicrotask(() => patternInputRef?.focus());
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setModalOpen(false);
    };
    window.addEventListener("keydown", onKey);
    onCleanup(() => window.removeEventListener("keydown", onKey));
  });

  const openNewRule = () => {
    setDraft({ ...DEFAULT_RULE_DRAFT(), id: `rule-${Date.now()}` });
    setModalOpen(true);
  };

  const openEditRule = (r: ProcessRule) => {
    setDraft({ ...r });
    setModalOpen(true);
  };

  const saveDraft = async (e: SubmitEvent) => {
    e.preventDefault();
    const d = draft();
    const pat = d.processPattern.trim();
    if (!pat) {
      props.arb.pushToast("info", "Process pattern is required", "Example: chrome.exe or node*.exe");
      return;
    }
    setSavingRule(true);
    try {
      const cleaned: ProcessRule = {
        ...d,
        id: d.id || `rule-${Date.now()}`,
        processPattern: pat,
        cpuCapPct: d.cpuCapPct && d.cpuCapPct > 0 ? d.cpuCapPct : null,
      };
      const res = await props.arb.upsertRule(cleaned);
      if (res) {
        props.arb.pushToast("success", `Rule saved for ${pat}`);
        setModalOpen(false);
      }
    } finally {
      setSavingRule(false);
    }
  };

  const toggleRuleEnabled = (r: ProcessRule, enabled: boolean) => {
    void props.arb.upsertRule({ ...r, enabled });
  };

  const handleExport = async () => {
    const json = await props.arb.exportConfigJson();
    if (json) {
      downloadText(`quasar-config-${new Date().toISOString().slice(0, 10)}.json`, json);
      props.arb.pushToast("success", "Configuration exported to JSON");
    }
  };

  const handleImportFile = async (e: Event) => {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      await props.arb.importConfigJson(text);
    } finally {
      input.value = "";
    }
  };

  const subsystems = createMemo(() => {
    const base = ["All", "ProBalance", "SmartTrim", "Energy", "Rule", "Manual", "JobCap"];
    const extra = new Set<string>();
    for (const entry of ledger()) {
      if (!base.includes(entry.subsystem)) extra.add(entry.subsystem);
    }
    return [...base, ...Array.from(extra)];
  });

  const filteredLedger = createMemo(() => {
    const sub = ledgerFilter();
    const q = ledgerSearch().trim().toLowerCase();
    return ledger().filter((entry) => {
      if (sub !== "All" && entry.subsystem !== sub) return false;
      if (
        q &&
        !entry.action.toLowerCase().includes(q) &&
        !entry.targetName.toLowerCase().includes(q) &&
        !entry.reason.toLowerCase().includes(q) &&
        !entry.apiCall.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  });

  const handleUndo = async (id: number) => {
    setUndoingId(id);
    try {
      await props.arb.undoLedgerEntry(id);
    } finally {
      setUndoingId(null);
    }
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · Automation & Auditability"
        title="Persistent Rules & Decision Ledger"
        subtitle="Define wildcard process rules that survive restarts and audit every Win32/NT kernel action with one-click Undo."
        actions={
          <div class="flex items-center gap-2 flex-wrap">
            <input
              ref={importInputRef}
              type="file"
              accept=".json,application/json"
              class="hidden"
              onChange={(e) => void handleImportFile(e)}
            />
            <Button size="sm" onClick={() => importInputRef?.click()}>
              <Upload size={13} /> Import JSON
            </Button>
            <Button size="sm" onClick={() => void handleExport()}>
              <Download size={13} /> Export JSON
            </Button>
            <Button size="sm" variant="primary" onClick={openNewRule}>
              <Plus size={14} /> New Rule
            </Button>
          </div>
        }
      />

      {/* Persistent Process Rules */}
      <Card>
        <CardHeader
          icon={<Bookmark size={17} />}
          title={`Persistent Process Rules (${rules().length})`}
          subtitle="Matches executables by exact name or * / ? wildcards whenever new instances launch."
        />

        <Show
          when={rules().length > 0}
          fallback={
            <EmptyState
              icon={<Bookmark size={20} />}
              title="No persistent rules configured"
              description="Create a rule here or click 'Save as Persistent Rule' inside the Process Inspector."
              action={
                <Button variant="primary" size="sm" onClick={openNewRule}>
                  <Plus size={13} /> Create First Rule
                </Button>
              }
            />
          }
        >
          <div class="divide-y divide-[var(--border)]">
            <For each={rules()}>
              {(rule) => (
                <div class="py-3 flex flex-wrap items-center justify-between gap-3">
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex items-center gap-2 flex-wrap">
                      <span class="num text-[13.5px] font-semibold text-[var(--fg)]">{rule.processPattern}</span>
                      <Show when={rule.priority}>
                        {(p) => <Badge tone="accent">Prio: {p()}</Badge>}
                      </Show>
                      <Show when={rule.ecoQos}>
                        {(e) => (
                          <Badge tone="ok">
                            EcoQoS: {e() === "backgroundOnly" ? "Auto-BG" : e()}
                          </Badge>
                        )}
                      </Show>
                      <Show when={rule.ioPriority}>
                        {(io) => <Badge tone="neutral">IO: {io()}</Badge>}
                      </Show>
                      <Show when={rule.memoryPriority}>
                        {(mp) => <Badge tone="neutral">M{mp()}</Badge>}
                      </Show>
                      <Show when={rule.cpuSetPreset}>
                        {(cs) => <Badge tone="info">CPU Set: {cs()}</Badge>}
                      </Show>
                      <Show when={rule.cpuCapPct}>
                        {(cap) => <Badge tone="warn">Cap {cap()}%</Badge>}
                      </Show>
                      <Show when={rule.excludeProbalance}>
                        <Badge tone="neutral">Skip ProBalance</Badge>
                      </Show>
                      <Show when={rule.excludeSmartTrim}>
                        <Badge tone="neutral">Skip SmartTrim</Badge>
                      </Show>
                    </div>
                    <Show when={rule.notes}>
                      <p class="text-[12px] text-[var(--fg-muted)]">{rule.notes}</p>
                    </Show>
                  </div>

                  <div class="flex items-center gap-2 shrink-0">
                    <Switch
                      label={`Enable rule ${rule.processPattern}`}
                      checked={rule.enabled}
                      onChange={(v) => toggleRuleEnabled(rule, v)}
                    />
                    <Button size="sm" variant="ghost" onClick={() => openEditRule(rule)}>
                      <Edit3 size={13} /> Edit
                    </Button>
                    <Show
                      when={confirmDeleteId() === rule.id}
                      fallback={
                        <Button size="sm" variant="ghost" onClick={() => setConfirmDeleteId(rule.id)}>
                          <Trash2 size={13} />
                        </Button>
                      }
                    >
                      <div class="flex items-center gap-1">
                        <Button size="sm" onClick={() => setConfirmDeleteId(null)}>
                          Cancel
                        </Button>
                        <Button
                          size="sm"
                          variant="danger"
                          onClick={() => {
                            setConfirmDeleteId(null);
                            void props.arb.deleteRule(rule.id);
                          }}
                        >
                          Delete
                        </Button>
                      </div>
                    </Show>
                  </div>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Card>

      {/* Explainable Decision Ledger */}
      <Card padding="none" class="overflow-hidden">
        <div class="p-4 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-[14px] font-semibold text-[var(--fg)] flex items-center gap-2">
              <ScrollText size={15} class="text-[var(--accent-text)]" /> Explainable Decision Ledger
            </h3>
            <p class="text-[12px] text-[var(--fg-muted)]">
              Records every automated and manual action with human-readable WHY, exact Win32/NT API call, and stateful Undo.
            </p>
          </div>

          <div class="flex items-center gap-2 flex-wrap">
            <Show
              when={!confirmClearLedger()}
              fallback={
                <div class="flex items-center gap-1.5">
                  <Button size="sm" onClick={() => setConfirmClearLedger(false)}>
                    Cancel
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={() => {
                      setConfirmClearLedger(false);
                      void props.arb.clearLedger();
                    }}
                  >
                    <AlertTriangle size={13} /> Confirm Clear
                  </Button>
                </div>
              }
            >
              <Button
                size="sm"
                variant="danger"
                disabled={ledger().length === 0}
                onClick={() => setConfirmClearLedger(true)}
              >
                <Trash2 size={13} /> Clear Ledger
              </Button>
            </Show>
          </div>
        </div>

        <div class="px-4 py-2.5 border-b border-[var(--border)] bg-[var(--surface-2)] flex flex-wrap items-center justify-between gap-2.5">
          <div class="flex items-center gap-1.5 flex-wrap">
            <For each={subsystems()}>
              {(sub) => (
                <Chip active={ledgerFilter() === sub} onClick={() => setLedgerFilter(sub)}>
                  {sub}
                </Chip>
              )}
            </For>
          </div>

          <div class="relative w-full sm:w-64">
            <Search
              size={14}
              class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)]"
            />
            <input
              type="text"
              value={ledgerSearch()}
              onInput={(e) => setLedgerSearch(e.currentTarget.value)}
              placeholder="Search WHY, target, or NT API..."
              aria-label="Search Decision Ledger"
              class="input pl-9 h-8 text-[12px]"
            />
          </div>
        </div>

        <Show
          when={filteredLedger().length > 0}
          fallback={
            <EmptyState
              icon={<ScrollText size={20} />}
              title="No ledger entries match"
              description="Kernel governance decisions and manual tweaks will appear here in real time."
            />
          }
        >
          <div class="divide-y divide-[var(--border)] max-h-[540px] overflow-y-auto">
            <For each={filteredLedger()}>
              {(entry) => (
                <div class="px-4 py-3 flex flex-col gap-1.5 hover:bg-[var(--surface-2-hover)] transition-colors">
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex items-center gap-2 flex-wrap">
                      <Show
                        when={entry.success}
                        fallback={<XCircle size={14} class="text-[var(--danger)] shrink-0" />}
                      >
                        <CheckCircle2 size={14} class="text-[var(--ok)] shrink-0" />
                      </Show>
                      <Badge tone={entry.success ? "accent" : "danger"}>{entry.subsystem}</Badge>
                      <span class="text-[13px] font-semibold text-[var(--fg)]">{entry.action}</span>
                      <span class="text-[12.5px] text-[var(--fg-muted)]">
                        → <span class="font-medium text-[var(--fg)]">{entry.targetName}</span>
                        <Show when={entry.targetPid != null}>
                          <span class="num text-[11.5px] text-[var(--fg-subtle)]"> (PID {entry.targetPid})</span>
                        </Show>
                      </span>
                    </div>

                    <div class="flex items-center gap-2 shrink-0">
                      <span class="num text-[11px] text-[var(--fg-subtle)]" title={fmtTime(entry.timestampMs)}>
                        {fmtTime(entry.timestampMs)} · {fmtAgo(entry.timestampMs)}
                      </span>
                      <Show when={entry.undoable}>
                        <Button
                          size="sm"
                          loading={undoingId() === entry.id}
                          onClick={() => void handleUndo(entry.id)}
                        >
                          <RotateCcw size={12} /> Undo
                        </Button>
                      </Show>
                    </div>
                  </div>

                  <div class="text-[12px] text-[var(--fg-muted)] leading-snug">
                    <span class="font-semibold text-[var(--fg)]">WHY:</span> {entry.reason}
                    <Show when={entry.detail}>
                      <span class="text-[var(--fg-subtle)]"> — {entry.detail}</span>
                    </Show>
                  </div>

                  <div class="flex items-center gap-1.5 text-[11px] text-[var(--fg-subtle)]">
                    <FileCode2 size={12} class="shrink-0" />
                    <code class="num bg-[var(--surface-2)] px-1.5 py-0.5 rounded border border-[var(--border)] truncate">
                      {entry.apiCall}
                    </code>
                  </div>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Card>

      {/* Focus-Managed Rule CRUD Modal */}
      <Show when={modalOpen()}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/55"
          onClick={(e) => {
            if (e.target === e.currentTarget) setModalOpen(false);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="rule-modal-title"
            class="popover relative w-full max-w-xl p-5 max-h-[90vh] overflow-y-auto"
          >
            <div class="flex items-center justify-between pb-3 mb-4 border-b border-[var(--border)]">
              <div>
                <div class="eyebrow">Persistent Rule Editor</div>
                <h2 id="rule-modal-title" class="text-[16px] font-semibold text-[var(--fg)]">
                  {rules().some((r) => r.id === draft().id) ? "Edit Process Rule" : "New Process Rule"}
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setModalOpen(false)}
                aria-label="Close modal"
                class="btn btn-icon btn-ghost"
              >
                <X size={16} />
              </button>
            </div>

            <form onSubmit={(e) => void saveDraft(e)} class="space-y-4">
              <div>
                <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-pattern">
                  Process Pattern (supports * and ? wildcards)
                </label>
                <input
                  id="rule-pattern"
                  ref={patternInputRef}
                  type="text"
                  value={draft().processPattern}
                  onInput={(e) => setDraft({ ...draft(), processPattern: e.currentTarget.value })}
                  placeholder="e.g. chrome.exe, rustc*.exe, ffmpeg.exe"
                  class="input"
                />
              </div>

              <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-prio">
                    CPU Priority Class
                  </label>
                  <select
                    id="rule-prio"
                    value={draft().priority ?? ""}
                    onChange={(e) => setDraft({ ...draft(), priority: e.currentTarget.value || null })}
                    class="input"
                  >
                    <option value="">Leave OS Default</option>
                    <option value="Idle">Idle</option>
                    <option value="BelowNormal">BelowNormal</option>
                    <option value="Normal">Normal</option>
                    <option value="AboveNormal">AboveNormal</option>
                    <option value="High">High</option>
                  </select>
                </div>

                <div>
                  <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-eco">
                    Efficiency Mode (EcoQoS)
                  </label>
                  <select
                    id="rule-eco"
                    value={draft().ecoQos ?? ""}
                    onChange={(e) => setDraft({ ...draft(), ecoQos: e.currentTarget.value || null })}
                    class="input"
                  >
                    <option value="">Leave OS Default</option>
                    <option value="on">Always ON</option>
                    <option value="off">Always OFF</option>
                    <option value="backgroundOnly">Auto-Background Only</option>
                  </select>
                </div>

                <div>
                  <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-io">
                    I/O Priority
                  </label>
                  <select
                    id="rule-io"
                    value={draft().ioPriority ?? ""}
                    onChange={(e) => setDraft({ ...draft(), ioPriority: e.currentTarget.value || null })}
                    class="input"
                  >
                    <option value="">Leave OS Default</option>
                    <option value="VeryLow">VeryLow</option>
                    <option value="Low">Low</option>
                    <option value="Normal">Normal</option>
                    <option value="High">High</option>
                  </select>
                </div>

                <div>
                  <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-mem">
                    Memory Priority
                  </label>
                  <select
                    id="rule-mem"
                    value={draft().memoryPriority != null ? String(draft().memoryPriority) : ""}
                    onChange={(e) =>
                      setDraft({
                        ...draft(),
                        memoryPriority: e.currentTarget.value ? Number(e.currentTarget.value) : null,
                      })
                    }
                    class="input"
                  >
                    <option value="">Leave OS Default</option>
                    <option value="1">M1 — Very Low</option>
                    <option value="2">M2 — Low</option>
                    <option value="3">M3 — Medium</option>
                    <option value="4">M4 — Below Normal</option>
                    <option value="5">M5 — Normal</option>
                  </select>
                </div>
              </div>

              <div>
                <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-cpuset">
                  Soft CPU Set Preset
                </label>
                <select
                  id="rule-cpuset"
                  value={draft().cpuSetPreset ?? ""}
                  onChange={(e) => setDraft({ ...draft(), cpuSetPreset: e.currentTarget.value || null })}
                  class="input"
                >
                  <option value="">OS Default (All Cores)</option>
                  <option value="pCores">P-Cores Only (Intel Hybrid)</option>
                  <option value="eCores">E-Cores Only (Intel Hybrid)</option>
                  <option value="ccd0">CCD 0 (Primary L3 Domain)</option>
                  <option value="ccd1">CCD 1 (Secondary L3 Domain)</option>
                  <option value="noSmt">Physical Cores Only (No-SMT)</option>
                </select>
              </div>

              <div class="glass-well p-3 space-y-2">
                <div class="flex items-center justify-between text-[12.5px]">
                  <span class="font-medium text-[var(--fg)]">Job Object Hard CPU Cap</span>
                  <span class="num font-semibold text-[var(--accent-text)]">
                    {(draft().cpuCapPct ?? 0) === 0 ? "Uncapped" : `${draft().cpuCapPct}%`}
                  </span>
                </div>
                <Slider
                  min={0}
                  max={100}
                  step={5}
                  value={draft().cpuCapPct ?? 0}
                  ariaLabel="Rule CPU Cap"
                  onInput={(v) => setDraft({ ...draft(), cpuCapPct: v === 0 ? null : v })}
                  onChange={(v) => setDraft({ ...draft(), cpuCapPct: v === 0 ? null : v })}
                />
              </div>

              <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <label class="glass-well px-3 py-2.5 flex items-center justify-between gap-2 cursor-pointer">
                  <span class="text-[12.5px] text-[var(--fg)]">Exclude from ProBalance</span>
                  <Switch
                    checked={draft().excludeProbalance}
                    onChange={(v) => setDraft({ ...draft(), excludeProbalance: v })}
                  />
                </label>
                <label class="glass-well px-3 py-2.5 flex items-center justify-between gap-2 cursor-pointer">
                  <span class="text-[12.5px] text-[var(--fg)]">Exclude from SmartTrim</span>
                  <Switch
                    checked={draft().excludeSmartTrim}
                    onChange={(v) => setDraft({ ...draft(), excludeSmartTrim: v })}
                  />
                </label>
              </div>

              <div>
                <label class="block text-[12px] font-medium text-[var(--fg)] mb-1" for="rule-notes">
                  Notes
                </label>
                <input
                  id="rule-notes"
                  type="text"
                  value={draft().notes}
                  onInput={(e) => setDraft({ ...draft(), notes: e.currentTarget.value })}
                  placeholder="Optional explanation for this rule..."
                  class="input"
                />
              </div>

              <div class="flex items-center justify-end gap-2 pt-3 border-t border-[var(--border)]">
                <Button onClick={() => setModalOpen(false)}>Cancel</Button>
                <Button type="submit" variant="primary" loading={savingRule()}>
                  Save Rule
                </Button>
              </div>
            </form>
          </div>
        </div>
      </Show>
    </div>
  );
}
