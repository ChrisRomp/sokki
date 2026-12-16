import React from "react";
import { useTranslation } from "react-i18next";
import { Radio } from "@/components/ui/Radio";
import { Tooltip } from "@/components/ui/Tooltip";

/** How good each model's meeting notes are, 1–5: blind judges on 7 real
 * calls (R16 set, 3 Dec 2026; docs/research/notes-paths-2026-12.md and
 * summary-mixups-2026-12.md). Keys as `selectedLanguageModel` gives them.
 * A model without a number is still being measured. */
export const NOTE_SCORES: Record<string, number> = {
  "claude_cli|sonnet": 4.9,
  "claude_cli|opus": 4.9,
  "codex_cli|": 3.7,
  "builtin|gemma-4-e4b": 2.4,
  // Not on the R16 set: Qwen 3.5 9B scored 2.3 where Gemma scored 3.25
  // (two blind raters, 4 meetings, 25 Nov 2026, meeting-summaries-2026-11.md);
  // on today's scale 2.4 × 2.3 / 3.25 ≈ 1.7. Shown so people see it's worse.
  "local|qwen3.5:9b": 1.7,
};

/** The models a Claude or ChatGPT subscription brings, through Claude Code
 * or Codex, best first. Sokki installs the CLI and opens its sign-in
 * (`set_up_llm_cli`). Codex's default model is GPT-6 Luna (ChatGPT Free
 * too); GPT-5.6 Terra is the strongest Codex allows with a ChatGPT account
 * (GPT-6.1 Terra only with an API key; R16 session, 3 Dec 2026). Opus left
 * out: no better than Sonnet here (Robin, 3 Dec 2026). Prices: claude.com
 * /pricing, learn.chatgpt.com/docs/pricing (3 Dec 2026). */
export const ACCOUNT_MODELS: {
  value: string;
  provider: string;
  model: string;
  name: string;
  /** The tool it runs through. */
  via: string;
  /** The plan it needs, and what that costs. */
  plan: string;
  priceKey: string;
  free?: boolean;
}[] = [
  {
    value: "claude_cli|sonnet",
    provider: "claude_cli",
    model: "sonnet",
    name: "Claude Sonnet 5.5",
    via: "Claude Code",
    plan: "Claude Pro",
    priceKey: "notesPaths.priceFrom20",
  },
  {
    value: "codex_cli|",
    provider: "codex_cli",
    model: "",
    name: "GPT-6 Luna",
    via: "Codex",
    plan: "ChatGPT Free",
    priceKey: "notesPaths.priceFree",
    free: true,
  },
  {
    value: "copilot_cli|",
    provider: "copilot_cli",
    model: "",
    name: "Copilot Fusion (Auto)",
    via: "GitHub Copilot",
    plan: "GitHub Copilot",
    priceKey: "notesPaths.priceFree",
    free: true,
  },
];

/** A small mark beside a model's name: "Lokal", "Kostenlos", "Dein Abo".
 * "Dein Abo" says on hover what Sokki does with it. */
export const Mark: React.FC<{
  kind: "local" | "free" | "yours";
  children: React.ReactNode;
  /** "Dein Abo": the account ("Claude") and the CLI ("Claude Code"). */
  account?: { name: string; cli: string };
}> = ({ kind, children, account }) =>
  kind === "yours" && account ? (
    <YoursMark account={account}>{children}</YoursMark>
  ) : (
    <MarkChip kind={kind}>{children}</MarkChip>
  );

const YoursMark: React.FC<{
  account: { name: string; cli: string };
  children: React.ReactNode;
}> = ({ account, children }) => {
  const { t } = useTranslation();
  return (
    <Tooltip text={t("notesPaths.yoursHint", account)}>
      <span className={`${CHIP} ${CHIP_KIND.yours}`} data-mark="yours">
        {children}
      </span>
    </Tooltip>
  );
};

const CHIP =
  "shrink-0 rounded-full border px-[6px] text-[10.5px] font-medium leading-[17px]";
const CHIP_KIND = {
  local: "border-[#e0b04a]/60 text-[#e9bf63]",
  free: "border-moss/60 text-moss",
  yours: "border-logo-primary/60 bg-logo-primary/10 text-accent-ink",
};

const MarkChip: React.FC<{
  kind: "local" | "free" | "yours";
  children: React.ReactNode;
}> = ({ kind, children }) => (
  <span className={`${CHIP} ${CHIP_KIND[kind]}`} data-mark={kind}>
    {children}
  </span>
);

/** "4,9" with a bar; the colour says local (amber) or not. No score: still
 * being measured. */
export const ScoreBar: React.FC<{
  score: number | undefined;
  local?: boolean;
  lang: string;
}> = ({ score, local, lang }) => {
  const { t } = useTranslation();
  if (score === undefined)
    return (
      <span className="text-[12px] text-ink-3" data-note-score="">
        {t("notesPaths.measuring")}
      </span>
    );
  return (
    <span
      className="inline-flex items-center gap-[8px] text-small tabular-nums text-ink-2"
      data-note-score={score}
    >
      <span className="relative h-[6px] w-[56px] overflow-hidden rounded-full bg-wash">
        <span
          className={`absolute inset-y-0 left-0 rounded-full ${local ? "bg-[#e0b04a]" : "bg-moss"}`}
          style={{ width: `${(score / 5) * 100}%` }}
        />
      </span>
      {`${score.toLocaleString(lang, { minimumFractionDigits: 1 })}/5`}
    </span>
  );
};

const GRID =
  "grid grid-cols-[18px_minmax(0,1fr)_120px_100px] items-center gap-x-[12px]";

/** One model: name with its marks and the tool under it, the plan it
 * needs with its price, its score. The same in setup and settings. */
export const NoteModelRow: React.FC<{
  value: string;
  name: string;
  marks?: React.ReactNode;
  line: string;
  plan: string;
  price?: string;
  score: React.ReactNode;
  selected: boolean;
  onPick: () => void;
}> = ({ value, name, marks, line, plan, price, score, selected, onPick }) => (
  <button
    type="button"
    role="radio"
    aria-checked={selected}
    onClick={onPick}
    className={`${GRID} w-full min-h-[48px] cursor-pointer border-t border-line px-[14px] py-[8px] text-start text-small first:border-t-0 focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${
      selected ? "bg-wash" : "hover:bg-wash/60"
    }`}
    data-note-model={value}
  >
    <Radio checked={selected} />
    <span className="flex min-w-0 flex-col">
      <span className="flex min-w-0 items-center gap-[6px]">
        <b className="truncate font-semibold text-text">{name}</b>
        {marks}
      </span>
      <span className="truncate text-[12px] text-ink-3">{line}</span>
    </span>
    <span className="flex flex-col text-[12.5px] leading-[16px] text-ink-2">
      {plan}
      {price && <span className="text-[11.5px] text-ink-3">{price}</span>}
    </span>
    <span className="flex justify-end">{score}</span>
  </button>
);
