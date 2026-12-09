// The fixture campaign's talk, in short: the test's driver (a stand-in mod, "test/driver") says which minigame and
// which actor is its host, and a round is started through the minigames mod's export, as a campaign's talk starts one
// after a yes to its host's question.
import * as log from "longshot/log";
import { event, load } from "longshot/mods";

event("test/driver:start").on(({ id, host }) => {
  void load("system/campaign-minigames")
    .then((lib) => lib.startRound(id, host ?? null))
    .then(
      (why) => log.info(`fixture: startRound ${id}: ${why ?? "on"}`),
      (e) => log.warn(`fixture: startRound ${id}: ${String(e)}`),
    );
});
