import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { Check, ChevronDown, Loader2, Lock, Sparkles } from "lucide-react";
import {
  commands,
  type TaskRow,
  type WaitingItem,
  type WorkflowsView,
} from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { openMeeting, openMeetingAt } from "@/stores/meetingStore";
import { Button } from "../../ui/Button";
import { useFormatLocale } from "../meetings/useFormatLocale";

/** Aufgaben: every task from every meeting, newest meeting first (design 1
 * "Liste + Erledigen lassen", standard A "Neue Aufgaben: Nichts tun ⌄",
 * Robin 2026-12-10). Ticking writes the box into the meeting's note.
 * "Erledigen lassen" hands one task to Claude Code or Codex; what it
 * prepared waits at the task itself, so nobody has to look for it in
 * Workflows (user feedback, 10 Dec: "rechts geht nochmal eine Sidebar
 * auf"). Out of the box nothing happens to new tasks. */

const POLL_MS = 4000;
type Filter = "open" | "all" | "done";

/** "angebot prüfen!" and "Angebot prüfen" are the same task. */
const norm = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
const key = (meeting: string, text: string) => `${meeting}\u0000${norm(text)}`;

const mmss = (ms: number) => {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
};

interface HandOffDone {
  meeting_id: string;
  text: string;
  ok: boolean;
  error: string | null;
}

export const TasksPage: React.FC = () => {
  const { t } = useTranslation();
  const locale = useFormatLocale();
  const [tasks, setTasks] = useState<TaskRow[] | null>(null);
  const [view, setView] = useState<WorkflowsView | null>(null);
  const [filter, setFilterState] = useState<Filter>("open");
  // Ticked here: stays (struck through) under "Offen" so a slip can be
  // undone, until the view changes.
  const [justTicked, setJustTicked] = useState<Set<string>>(new Set());
  const setFilter = (f: Filter) => {
    setJustTicked(new Set());
    setFilterState(f);
  };
  // Tasks handed over and still running, by key.
  const [running, setRunning] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    const [a, b] = await Promise.all([
      commands.tasksList(),
      commands.workflowsView(),
    ]);
    if (a.status === "ok") setTasks(a.data);
    if (b.status === "ok") setView(b.data);
  }, []);
  useEffect(() => {
    void load();
    const id = window.setInterval(() => void load(), POLL_MS);
    return () => window.clearInterval(id);
  }, [load]);
  useEffect(() => {
    const un = listen<HandOffDone>("task-hand-off-done", (e) => {
      const k = key(e.payload.meeting_id, e.payload.text);
      setRunning((r) => {
        const { [k]: _, ...rest } = r;
        return rest;
      });
      if (!e.payload.ok)
        notify({
          title: t("tasks.handOffFailed"),
          detail: e.payload.error ?? undefined,
          level: "error",
        });
      void load();
    });
    return () => void un.then((f) => f());
  }, [load, t]);

  const installed = view?.agents.filter((a) => a.installed) ?? [];
  const agentLabel = (id: string) =>
    view?.agents.find((a) => a.id === id)?.label ?? id;

  // What waits, at the task it was prepared for.
  const waitingAt = useMemo(() => {
    const m = new Map<string, WaitingItem[]>();
    for (const w of view?.waiting ?? []) {
      const k = key(w.meeting_id, w.task);
      m.set(k, [...(m.get(k) ?? []), w]);
    }
    return m;
  }, [view]);

  const tick = async (row: TaskRow, done: boolean) => {
    setJustTicked((j) => new Set(j).add(key(row.meeting_id, row.text)));
    // At once; the note follows.
    setTasks((ts) =>
      (ts ?? []).map((x) =>
        x.meeting_id === row.meeting_id && x.text === row.text
          ? { ...x, done }
          : x,
      ),
    );
    const r = await commands.taskSetDone(row.meeting_id, row.text, done);
    if (r.status === "error") {
      notify({ title: r.error, level: "error" });
      void load();
    }
  };

  const handOff = async (row: TaskRow, agent: string) => {
    const k = key(row.meeting_id, row.text);
    setRunning((r) => ({ ...r, [k]: agent }));
    const r = await commands.taskHandOff(row.meeting_id, row.text, agent);
    if (r.status === "error") {
      setRunning(({ [k]: _, ...rest }) => rest);
      notify({ title: r.error, level: "error" });
    }
  };

  const act = async (w: WaitingItem, action: string) => {
    setBusy(`${w.meeting_id}/${w.item_id}`);
    const r = await commands.workflowsItem(w.meeting_id, w.item_id, action);
    setBusy(null);
    if (r.status === "ok") {
      setView(r.data);
      if (action === "send") notify({ title: t("workflows.sent") });
    } else notify({ title: r.error, level: "error" });
  };

  const setStandard = async (on: boolean, agent: string) => {
    setView((v) => (v ? { ...v, tasks: { ...v.tasks, on, agent } } : v));
    const r = await commands.workflowsSetTasks(on, agent);
    if (r.status === "ok") setView(r.data);
    else notify({ title: r.error, level: "error" });
  };

  if (!tasks || !view) return null;

  const counts = {
    open: tasks.filter((x) => !x.done).length,
    all: tasks.length,
    done: tasks.filter((x) => x.done).length,
  };
  const shown = tasks.filter((x) =>
    filter === "all"
      ? true
      : filter === "open"
        ? !x.done || justTicked.has(key(x.meeting_id, x.text))
        : x.done || justTicked.has(key(x.meeting_id, x.text)),
  );
  // By meeting, in the index's order (newest first).
  const groups: { id: string; title: string; date: string; rows: TaskRow[] }[] =
    [];
  for (const row of shown) {
    const g = groups.find((x) => x.id === row.meeting_id);
    if (g) g.rows.push(row);
    else
      groups.push({
        id: row.meeting_id,
        title: row.meeting_title,
        date: row.date,
        rows: [row],
      });
  }
  // Prepared for a task the list doesn't show under that name: at its
  // meeting, so nothing that waits gets lost.
  const shownKeys = new Set(tasks.map((x) => key(x.meeting_id, x.text)));
  const strays = (view.waiting ?? []).filter(
    (w) => !shownKeys.has(key(w.meeting_id, w.task)),
  );

  const day = (iso: string) => {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "";
    return new Intl.DateTimeFormat(locale, {
      weekday: "short",
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    }).format(d);
  };

  return (
    <div
      className="max-w-3xl w-full mx-auto flex flex-col gap-4 pb-10"
      data-testid="tasks-page"
    >
      <div>
        <h1 className="text-[22px] font-semibold">{t("tasks.title")}</h1>
        <p className="text-[13px] text-ink-3">{t("tasks.subtitle")}</p>
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <div role="tablist" className="flex gap-1">
          {(["open", "all", "done"] as Filter[]).map((f) => (
            <button
              key={f}
              type="button"
              role="tab"
              aria-selected={filter === f}
              data-testid={`tasks-filter-${f}`}
              onClick={() => setFilter(f)}
              className={`h-7 px-2.5 rounded-lg text-[12.5px] cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${
                filter === f
                  ? "bg-line text-text font-medium"
                  : "text-ink-2 hover:bg-wash"
              }`}
            >
              {t(`tasks.filter.${f}`)}{" "}
              <span className="text-ink-3 tabular-nums">{counts[f]}</span>
            </button>
          ))}
        </div>
        <Standard
          view={view}
          installed={installed.map((a) => a.id)}
          label={agentLabel}
          onChange={setStandard}
        />
      </div>

      {groups.length === 0 && strays.length === 0 && (
        <p
          className="text-[13px] text-ink-3 py-10 text-center"
          data-testid="tasks-empty"
        >
          {filter === "done" ? t("tasks.noneDone") : t("tasks.none")}
        </p>
      )}

      {groups.map((g) => (
        <section key={g.id} className="flex flex-col" data-testid="tasks-group">
          <div className="flex items-baseline gap-2 px-1 pb-1.5 border-b border-line">
            <h2 className="text-[13px] font-semibold truncate">
              {g.title || t("tasks.untitled")}
            </h2>
            <span className="text-[12px] text-ink-3 shrink-0">
              {day(g.date)}
            </span>
            <button
              type="button"
              onClick={() => openMeeting(g.id)}
              className="ms-auto text-[12px] text-ink-3 hover:text-text cursor-pointer shrink-0"
            >
              {t("tasks.openNote")} ›
            </button>
          </div>
          {g.rows.map((row) => {
            const k = key(row.meeting_id, row.text);
            return (
              <Row
                key={k}
                row={row}
                waiting={waitingAt.get(k) ?? []}
                running={running[k] ? agentLabel(running[k]) : null}
                installed={installed.map((a) => ({ id: a.id, label: a.label }))}
                busy={busy}
                onTick={(d) => void tick(row, d)}
                onHandOff={(a) => void handOff(row, a)}
                onAct={(w, a) => void act(w, a)}
              />
            );
          })}
          {strays
            .filter((w) => w.meeting_id === g.id)
            .map((w) => (
              <div key={w.item_id} className="ps-9 pt-2">
                <Prepared w={w} busy={busy} onAct={(a) => void act(w, a)} />
              </div>
            ))}
        </section>
      ))}
      {strays
        .filter((w) => !groups.some((g) => g.id === w.meeting_id))
        .map((w) => (
          <Prepared
            key={`${w.meeting_id}/${w.item_id}`}
            w={w}
            busy={busy}
            onAct={(a) => void act(w, a)}
          />
        ))}
    </div>
  );
};

/** "Neue Aufgaben: Nichts tun ⌄", always on top of the page (standard A).
 * The same switch as Workflows › "Aufgaben abarbeiten lassen". */
const Standard: React.FC<{
  view: WorkflowsView;
  installed: string[];
  label: (id: string) => string;
  onChange: (on: boolean, agent: string) => void;
}> = ({ view, installed, label, onChange }) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  const current = view.tasks.on
    ? t("tasks.standard.prepareWith", { agent: label(view.tasks.agent) })
    : t("tasks.standard.nothing");
  const options: {
    on: boolean;
    agent: string;
    title: string;
    sub: string;
    ok: boolean;
  }[] = [
    {
      on: false,
      agent: view.tasks.agent,
      title: t("tasks.standard.nothing"),
      sub: t("tasks.standard.nothingSub"),
      ok: true,
    },
    ...(["claude", "codex"] as const).map((id) => ({
      on: true,
      agent: id,
      title: t("tasks.standard.prepareWith", { agent: label(id) }),
      sub: installed.includes(id)
        ? t("tasks.standard.prepareSub", {
            cmd: id === "codex" ? "codex exec" : "claude -p",
          })
        : t("tasks.standard.notInstalled"),
      ok: installed.includes(id),
    })),
  ];
  return (
    <div
      ref={ref}
      className="relative ms-auto flex items-center gap-2 text-[12.5px]"
    >
      <span className="text-ink-3">{t("tasks.standard.label")}</span>
      <button
        type="button"
        data-testid="tasks-standard"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="h-7 px-2.5 rounded-lg bg-wash border border-line inline-flex items-center gap-1.5 cursor-pointer hover:bg-line focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
      >
        {current}
        <ChevronDown size={13} className="text-ink-3" />
      </button>
      {open && (
        <div
          role="menu"
          className="absolute end-0 top-9 z-20 w-[320px] rounded-xl border border-line bg-[var(--vb-sidebar)] shadow-xl p-1.5"
        >
          <div className="px-2.5 pt-1.5 pb-1 text-[11.5px] text-ink-3">
            {t("tasks.standard.question")}
          </div>
          {options.map((o) => {
            const on =
              o.on === view.tasks.on && (!o.on || o.agent === view.tasks.agent);
            return (
              <button
                key={o.on ? o.agent : "none"}
                type="button"
                role="menuitemradio"
                aria-checked={on}
                disabled={!o.ok}
                data-testid={`tasks-standard-${o.on ? o.agent : "none"}`}
                onClick={() => {
                  setOpen(false);
                  onChange(o.on, o.agent);
                }}
                className="w-full flex items-start gap-2 px-2.5 py-2 rounded-lg text-start cursor-pointer hover:bg-wash disabled:opacity-50 disabled:cursor-default"
              >
                <span className="size-4 mt-0.5 shrink-0 text-logo-primary">
                  {on && <Check size={15} />}
                </span>
                <span className="flex flex-col">
                  <span className="text-[13px] text-text">{o.title}</span>
                  <span className="text-[11.5px] leading-4 text-ink-3">
                    {o.sub}
                  </span>
                </span>
              </button>
            );
          })}
          <p className="px-2.5 pt-1.5 pb-1 text-[11.5px] leading-4 text-ink-3 border-t border-line mt-1">
            {t("tasks.standard.footnote")}
          </p>
        </div>
      )}
    </div>
  );
};

const Row: React.FC<{
  row: TaskRow;
  waiting: WaitingItem[];
  running: string | null;
  installed: { id: string; label: string }[];
  busy: string | null;
  onTick: (done: boolean) => void;
  onHandOff: (agent: string) => void;
  onAct: (w: WaitingItem, action: string) => void;
}> = ({ row, waiting, running, installed, busy, onTick, onHandOff, onAct }) => {
  const { t } = useTranslation();
  const [menu, setMenu] = useState(false);
  const owner = row.mine ? t("tasks.me") : row.owner;
  const canHandOff =
    !row.done && !running && waiting.length === 0 && installed.length > 0;
  return (
    <div
      className="group relative flex gap-3 px-1 py-2.5 border-b border-line/60"
      data-testid="task-row"
    >
      <input
        type="checkbox"
        checked={row.done}
        onChange={(e) => onTick(e.target.checked)}
        aria-label={row.text}
        className="mt-[3px] size-4 shrink-0 cursor-pointer accent-[var(--color-logo-primary)]"
      />
      <div className="flex-1 min-w-0 flex flex-col gap-1">
        <div className="flex items-start gap-2">
          <span
            className={`text-[13.5px] leading-5 select-text ${row.done ? "line-through text-ink-3" : ""}`}
          >
            {row.text}
          </span>
          <span className="ms-auto flex items-center gap-1.5 shrink-0">
            {owner && (
              <span
                className={`text-[11.5px] px-1.5 h-5 inline-flex items-center rounded-md ${row.mine ? "bg-logo-primary/15 text-text" : "bg-wash text-ink-2"}`}
              >
                {owner}
              </span>
            )}
            {row.due_text && (
              <span className="text-[11.5px] px-1.5 h-5 inline-flex items-center rounded-md bg-wash text-ink-2">
                {row.due_text}
              </span>
            )}
          </span>
        </div>
        {(row.quote || row.at_ms != null) && (
          <div className="flex items-start gap-2 text-[12px] leading-[17px] text-ink-3">
            {row.at_ms != null && (
              <button
                type="button"
                onClick={() => openMeetingAt(row.meeting_id, row.at_ms)}
                className="tabular-nums text-ink-2 hover:text-text underline-offset-2 hover:underline cursor-pointer shrink-0"
                title={t("tasks.jump")}
              >
                {mmss(row.at_ms)}
              </button>
            )}
            {row.quote && <span className="select-text">„{row.quote}“</span>}
          </div>
        )}
        {running && (
          <div
            className="text-[12px] text-ink-2 inline-flex items-center gap-1.5"
            data-testid="task-running"
          >
            <Loader2 size={12} className="animate-spin" />
            {t("tasks.running", { agent: running })}
          </div>
        )}
        {waiting.map((w) => (
          <Prepared
            key={w.item_id}
            w={w}
            busy={busy}
            onAct={(a) => onAct(w, a)}
          />
        ))}
      </div>
      {canHandOff && (
        <div className="absolute end-1 top-2 z-10 rounded-lg bg-background ps-2 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
          <Button
            size="sm"
            variant="secondary"
            data-testid="task-hand-off"
            className="!py-0 !px-2 h-[24px] !text-[12px] inline-flex items-center gap-1"
            onClick={() =>
              installed.length === 1
                ? onHandOff(installed[0].id)
                : setMenu((m) => !m)
            }
          >
            <Sparkles size={12} />
            {t("tasks.handOff")}
          </Button>
          {menu && (
            <div
              role="menu"
              className="absolute end-0 top-7 z-20 w-[260px] rounded-xl border border-line bg-[var(--vb-sidebar)] shadow-xl p-1.5"
            >
              {installed.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenu(false);
                    onHandOff(a.id);
                  }}
                  className="w-full flex flex-col px-2.5 py-2 rounded-lg text-start cursor-pointer hover:bg-wash"
                >
                  <span className="text-[13px]">
                    {t("tasks.prepareWith", { agent: a.label })}
                  </span>
                  <span className="text-[11.5px] leading-4 text-ink-3">
                    {t("tasks.prepareWithSub")}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

/** What the agent prepared, with Senden / Öffnen / Erledigt / Verwerfen:
 * the same actions Workflows had (`workflows_item`). */
const Prepared: React.FC<{
  w: WaitingItem;
  busy: string | null;
  onAct: (action: string) => void;
}> = ({ w, busy, onAct }) => {
  const { t } = useTranslation();
  const b = busy === `${w.meeting_id}/${w.item_id}`;
  return (
    <div
      className="mt-1 rounded-xl border border-logo-primary/40 bg-logo-primary/5 p-3 flex flex-col gap-2"
      data-testid="waiting-item"
    >
      <div className="text-[11.5px] text-ink-3">
        {t("tasks.prepared", { agent: w.agent })}
      </div>
      <div className="text-[13px] font-semibold">{w.title}</div>
      {w.summary && (
        <p className="text-[12.5px] leading-[18px] text-ink-2 select-text">
          {w.summary}
        </p>
      )}
      {w.kind === "mail" && (
        <div className="rounded-lg bg-wash px-3 py-2 text-[12.5px] leading-[18px] select-text">
          <div className="text-ink-3">
            {t("workflows.mailTo")}{" "}
            <span className="text-text">
              {w.to.length ? w.to.join(", ") : t("workflows.noRecipient")}
            </span>
          </div>
          <div className="text-ink-3">
            {t("workflows.mailSubject")}{" "}
            <span className="text-text">{w.subject}</span>
          </div>
          <div className="mt-2 whitespace-pre-wrap">{w.body}</div>
        </div>
      )}
      <div className="flex items-center gap-2">
        <span className="text-[11px] text-ink-3 inline-flex items-center gap-1">
          <Lock size={11} />
          {t("workflows.onlyYouSend")}
        </span>
        <span className="ms-auto flex gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={b}
            onClick={() => onAct("drop")}
          >
            {t("workflows.drop")}
          </Button>
          {w.kind === "file" && (
            <Button
              size="sm"
              variant="secondary"
              disabled={b}
              onClick={() => onAct("open")}
            >
              {t("workflows.open")}
            </Button>
          )}
          {w.kind === "mail" && w.to.length > 0 ? (
            <Button size="sm" disabled={b} onClick={() => onAct("send")}>
              {b ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                t("workflows.sendMail")
              )}
            </Button>
          ) : (
            <Button size="sm" disabled={b} onClick={() => onAct("done")}>
              {t("workflows.done")}
            </Button>
          )}
        </span>
      </div>
    </div>
  );
};
