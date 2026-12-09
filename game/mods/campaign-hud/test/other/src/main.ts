// Its own "battle" from its 10th frame (the teller has one by the same id); at its 60th frame a second line, "note".
import { update } from "longshot/game";
import { load } from "longshot/mods";

type Hud = { show(id: string, text: string | null): Promise<void> };
const say = (id: string, text: string | null): void =>
  void (load("system/campaign-hud") as Promise<Hud | null>).then((hud) => hud?.show(id, text));

let n = 0;
const sub = update.on(() => {
  n++;
  if (n === 10) say("battle", "Other 1");
  if (n < 60) return;
  say("note", "Other 2");
  sub.off();
});
