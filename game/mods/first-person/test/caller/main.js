// A mod that turns the first-person view on and off, for system/first-person's tests: it calls what the test's driver
// (a stand-in, test/driver) says in its event "do" ("enable" or "disable"), and logs the answer.
import log from "longshot/log";
import { event } from "longshot/mods";
import { disable, enable } from "mod:system/first-person";

event("test/driver:do").on(async (op) => {
  log.info(`${op} ${await (op === "enable" ? enable() : disable())}`);
});
