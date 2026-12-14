import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { platform } from "@tauri-apps/plugin-os";
import { Loader2 } from "lucide-react";
import { commands, type Fix } from "@/bindings";

/**
 * One-click fixes (docs/design/fix-in-place.md). Robin, 14 Dec 2026: "Never
 * do such a flow: The user needs to go manualy in settings and find the
 * right thing … It should right there be a one click that starts exactly
 * the resetup". Rust says which fix ends a problem (`src-tauri/src/fix.rs`);
 * this is the one button that does it, wherever the problem shows: a
 * notice, a line on a note, a settings row.
 */

/** What the button says. */
export const fixLabel = (t: TFunction, fix: Fix): string => {
  switch (fix.kind) {
    case "reconnect_gmail":
      return t("fix.reconnectGmail");
    case "reconnect_slack":
      return t("fix.reconnectSlack");
    case "reconnect_google_calendar":
      return t("fix.reconnectGoogle");
    case "system_settings":
      return platform() === "windows"
        ? t("fix.openWindowsSettings")
        : t("fix.openSystemSettings");
    case "open_section":
      return fix.section === "models"
        ? t("fix.openModels")
        : fix.section === "sound"
          ? t("fix.openSound")
          : t("fix.openSettings");
  }
};

/** A sign-in that waits for the person at the provider's page. */
const waitsForSignIn = (fix: Fix) =>
  fix.kind !== "system_settings" && fix.kind !== "open_section";

/** Runs the fix; `null` when it worked, else the error. */
export const runFix = async (fix: Fix): Promise<string | null> => {
  const r = await commands
    .runFix(fix)
    .catch((e) => ({ status: "error" as const, error: String(e) }));
  return r.status === "error" ? r.error : null;
};

interface FixButtonProps {
  fix: Fix;
  /** "small" in a notice or on a note; "row" in a settings row. */
  size?: "small" | "row";
  className?: string;
}

/**
 * The button. A sign-in shows "Waiting for the sign-in…" until Google or
 * Slack answers (up to 5 minutes, `fix.rs`); what failed is then done again
 * by Sokki and the line goes by itself. A settings pane just opens.
 */
export const FixButton: React.FC<FixButtonProps> = ({
  fix,
  size = "small",
  className = "",
}) => {
  const { t } = useTranslation();
  const [state, setState] = useState<"idle" | "waiting" | "failed">("idle");
  const click = async () => {
    if (state === "waiting") return;
    if (waitsForSignIn(fix)) setState("waiting");
    const error = await runFix(fix);
    setState(error ? "failed" : "idle");
  };
  const height = size === "row" ? "h-7" : "h-6";
  return (
    <span
      data-fix={fix.kind}
      className={`inline-flex flex-wrap items-center gap-x-2 gap-y-1 ${className}`}
    >
      <button
        type="button"
        onClick={() => void click()}
        aria-busy={state === "waiting"}
        className={`${height} inline-flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md bg-background-ui px-2.5 text-[12px] font-medium text-white hover:bg-background-ui-hover focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary`}
      >
        {state === "waiting" && (
          <Loader2 width={12} height={12} className="animate-spin" />
        )}
        {state === "waiting" ? t("fix.waiting") : fixLabel(t, fix)}
      </button>
      {state === "failed" && (
        <span className="text-[12px] text-error">{t("fix.failed")}</span>
      )}
    </span>
  );
};
