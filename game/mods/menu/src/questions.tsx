// The questions drawn in the page's stead: the game's own (Restart Needed, the Output resolution preview's Keep
// changes? and its countdown, from its status), and the menu's asking (a row's `confirm`, a binding another control
// uses: Rebind or Cancel); and the power menu's dialog (Save, Restart, Quit).

import { Text, styles, useEffect, useRef, useState } from "longshot/ui";
import type { UiNode } from "longshot/ui";
import { Button, Column, Note, Page, PageBody, Row, Section } from "longshot/ui/kit";
import * as host from "longshot/settings-host";
import type { SettingsHostStatus } from "longshot/settings-host";
import { t } from "longshot/i18n";
import { listOf, questionOf } from "./view.ts";
import type { Asking, Power } from "./view.ts";
import { settle, st } from "./shared.ts";
import type { Go } from "./shared.ts";

/** (the buttons set apart from the text above them) */
const own = styles({ answers: { margin: { top: "$space.3" } } });

/** A question in the page's stead: its title, its text, a line under it, and its buttons, side by side or (`stacked`)
 *  one under another. */
function Question({ title, text, hint, stacked, children }: { title: string; text: string; hint?: string;
  stacked?: boolean; children?: UiNode }) {
  return (
    <Page>
      <PageBody>
        <Section title={title} collapsible={false}>
          <Note>{text}</Note>
          {hint ? <Note tone="muted">{hint}</Note> : null}
          {stacked ? <Column gap="$space.1" style={[st.line, own.answers]}>{children}</Column>
            : <Row style={[st.line, own.answers]}>{children}</Row>}
        </Section>
      </PageBody>
    </Page>
  );
}

/** The game's question waiting (Restart Needed, Keep changes?), over everything, or null; the restart's default is
 *  Restart Now. */
export function gameQuestion(status: SettingsHostStatus): UiNode | null {
  const q = questionOf(status.question, status.previewSeconds, listOf(status.restart, (k, v) => t(k, v)));
  if (!q)
    return null;
  return (
    <Question title={t(q.title)} text={t(q.text.key, [...q.text.vars])} hint={q.hint ? t(q.hint) : undefined}>
      <Button focusKey="@no" autoFocus={!q.yesDefault} onPress={() => settle("@ask", host.answer(false))}>
        {t(q.no)}
      </Button>
      <Button focusKey="@yes" autoFocus={q.yesDefault} onPress={() => settle("@ask", host.answer(true))}>
        {t(q.yes)}
      </Button>
    </Question>
  );
}

/** The menu's own question (a row's confirm, a binding's swap): yes does what was asked. */
export function Asked({ a, go }: { a: Asking; go: Go }) {
  const yes = () => {
    go({ kind: "answered" });
    switch (a.then.kind) {
      case "press": settle(a.key, host.press(a.key)); break;
      case "set": settle(a.key, host.set(a.key, a.then.value)); break;
      case "bind": settle(a.key, host.bind(a.key, a.then.slot, a.then.input, true)); break;
    }
  };
  return (
    <Question title={a.title} text={a.question}>
      <Button focusKey="@yes" autoFocus={a.yesDefault} onPress={yes}>
        <Text style={a.yesDefault ? undefined : st.danger}>{a.yes}</Text>
      </Button>
      <Button focusKey="@no" autoFocus={!a.yesDefault} onPress={() => go({ kind: "answered" })}>
        {t("Cancel")}
      </Button>
    </Question>
  );
}

type SaveStatus = SettingsHostStatus["save"];

export function usePowerSave(power: Power | null | undefined, open: boolean, status: SettingsHostStatus, go: Go) {
  const lastRun = useRef<number | null>(null);
  const pending = useRef<Power | null>(null);
  const [result, setResult] = useState<SaveStatus | null>(null);
  const cancel = () => {
    const p = pending.current;
    pending.current = null;
    if (p?.then && p.run !== null) {
      const key = `cancel_save_power/${p.run}`;
      settle("cancel_save_power", host.press(key));
    }
  };
  const dismiss = () => {
    cancel();
    go({ kind: "power", power: null });
  };
  const submit = (p: Power) => {
    if (pending.current)
      return;
    const key = p.then ? "save_power" : "save";
    const before = host.status().save?.run;
    const pressed = host.press(key);
    const after = host.status().save?.run;
    const last = lastRun.current;
    // The status may still show an earlier request. Order request numbers across the unsigned wrap.
    const base = last !== null && (before === undefined || ((before - last) >>> 0) >= 0x80000000)
      ? last : before ?? 0;
    const run = after !== undefined && after !== before ? after : (base + 1) >>> 0;
    const requested = { ...p, run };
    lastRun.current = run;
    pending.current = requested;
    setResult(null);
    go({ kind: "power", power: requested });
    const refused = () => {
      if (pending.current !== requested)
        return;
      pending.current = null;
      lastRun.current = last;
      setResult({ run, state: "failed", why: "" });
    };
    settle(key, pressed);
    void pressed.then((ok) => {
      if (!ok)
        refused();
    }, refused);
  };
  const save = status.save;
  useEffect(() => {
    if (!power) {
      cancel();
      return;
    }
    if (!open) {
      dismiss();
      return;
    }
    if (pending.current !== power || !save || save.run !== power.run)
      return;
    if (save.state === "failed")
      cancel();
    else if (save.state === "saved" && !status.question)
      pending.current = null;
    else
      return;
    setResult(save);
    if (save.state === "saved" && power.then) {
      dismiss();
      settle(power.then, host.press(power.then));
    }
  }, [power, open, status.question, save?.run, save?.state, save?.why]);
  return { submit, dismiss, result };
}

function failure(why: SettingsHostStatus["save"]["why"]): string {
  switch (why) {
    case "cutscene": return t("You can't save during a conversation or cutscene.");
    case "loading": return t("You can't save while the game is loading.");
    case "title": return t("You can't save on the title screen.");
    case "paused": return t("Close the game's pause menu and try again.");
    case "busy": return t("Saving is delayed. The game may save once Link reaches a safe position.");
    case "pending": return t("A previous save is still pending. It may finish later.");
    case "no_slot": return t("No autosave slot is available.");
    case "open_failed": return t("The game couldn't open the save file. Check access to the save folder. The game may still save later.");
    case "commit_failed": return t("The game couldn't finish saving. It may still save later.");
    default: return t("The game couldn't be saved now.");
  }
}

export function PowerQuestion({ p, result, submit, dismiss }: { p: Power; result: SaveStatus | null;
  submit: (p: Power) => void; dismiss: () => void }) {
  const state = p.run === null ? null : result?.state ?? "saving";
  const act = () => {
    dismiss();
    if (p.then)
      settle(p.then, host.press(p.then));
  };
  const title = t(p.then === "restart" ? "Restart" : p.then === "quit" ? "Quit" : "Save");
  if (state === null) {
    const restart = p.then === "restart";
    return (
      <Question title={title} text={p.question} stacked>
        <Button focusKey="@no" autoFocus onPress={dismiss}>{t("Cancel")}</Button>
        <Button focusKey="@save" onPress={() => submit(p)}>
          {t(restart ? "Save and Restart" : "Save and Quit")}
        </Button>
        <Button focusKey="@yes" onPress={act}>
          <Text style={st.danger}>{t(restart ? "Restart without saving" : "Quit without saving")}</Text>
        </Button>
      </Question>
    );
  }
  const text = state === "saved" ? t("Game saved.")
    : state === "failed" ? failure(result?.why ?? "") : t("Saving…");
  return (
    <Question title={title} text={text}>
      <Button focusKey="@no" autoFocus onPress={dismiss}>{t(state === "saving" && p.then ? "Cancel" : "OK")}</Button>
    </Question>
  );
}
