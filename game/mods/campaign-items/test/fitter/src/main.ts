// Fits the Ember Blade's two mounts 0.3 m down the sword once Link has 777 rupees (the test's sign), through the
// items' export, as a dev eval would.
import { update } from "longshot/game";
import { load } from "longshot/mods";
import player from "longshot/player";

type Items = { fitMount(id: string, place: string, value: unknown): Promise<string> };
const MOUNT = { pitch: -90, offset: [0, 0, -0.3] };

const sub = update.on(() => {
  if (player.state()?.rupees !== 777) return;
  sub.off();
  void (load("system/campaign-items") as Promise<Items | null>).then(async (items) => {
    await items?.fitMount("ember-blade", "drawn", MOUNT);
    await items?.fitMount("ember-blade", "sheathed", MOUNT);
  });
});
