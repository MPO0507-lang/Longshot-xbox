#!/usr/bin/env python3
"""Exercise the power menu’s Save actions in a disposable profile with the game paused."""

import argparse
from contextlib import closing
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time
import tomllib


ROOT = Path(__file__).resolve().parents[1]
TASK = ROOT / "work/paused-power"
sys.path.insert(0, str(ROOT / "scripts"))
import longshot_bridge as bridge  # noqa: E402
import longshot_saves as saves  # noqa: E402


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def game_key(name):
    mask = 0xFFFFFFFF

    def rotate(value, count):
        return ((value << count) | (value >> (32 - count))) & mask

    data = name.encode("ascii")
    result = 0
    for at in range(0, len(data), 4):
        chunk = data[at : at + 4]
        value = int.from_bytes(chunk, "little") * 0xCC9E2D51 & mask
        result ^= rotate(value, 15) * 0x1B873593 & mask
        if len(chunk) == 4:
            result = (rotate(result, 13) * 5 + 0xE6546B64) & mask
    result ^= len(data)
    result = (result ^ (result >> 16)) * 0x85EBCA6B & mask
    result = (result ^ (result >> 13)) * 0xC2B2AE35 & mask
    return result ^ (result >> 16)


def autosave_marker(caption):
    header = caption[: saves.CAPTION_JPEG_LEN]
    marker = game_key("CaptionData.IsAutoSave").to_bytes(4, "little")
    at = header.find(marker)
    dates = saves.caption_dates(caption)
    require(
        header.count(marker) == 1 and at + 8 <= len(header) and at % 8 == dates["year"][0] % 8,
        "Ambiguous autosave marker in caption.",
    )
    value = saves.u32le(header, at + 4)
    require(value in (0, 1), "Invalid autosave marker in caption.")
    return at, bool(value)


def inventory(root):
    bridge.plain_tree(str(root))
    result = {}
    for slot in sorted(root.glob("slot_*")):
        require(slot.is_dir() and not slot.is_symlink(), "Unexpected save entry.")
        require(
            all(path.is_file() and not path.is_symlink() for path in slot.iterdir()),
            "Unexpected non-file in save slot.",
        )
        files = {path.name: digest(path) for path in sorted(slot.iterdir())}
        caption = (slot / "caption.sav").read_bytes()
        _, auto = autosave_marker(caption)
        layout = saves.caption_layout(caption)
        result[slot.name] = {"files": files, "auto": auto, "scene": layout["scene"], "map": layout["map"]}
    return result


def seed_manual_control(root):
    """Make a second disposable slot by copying the repo fixture and clearing its actual autosave flag."""
    source, target = root / "slot_00", root / "slot_01"
    require(source.is_dir() and not target.exists(), "Unexpected save fixture layout.")
    shutil.copytree(source, target)
    caption_path = target / "caption.sav"
    caption = bytearray(caption_path.read_bytes())
    at, is_auto = autosave_marker(caption)
    require(is_auto, "Repository fixture is not marked as an autosave.")
    caption[at + 4 : at + 8] = (0).to_bytes(4, "little")
    caption_path.write_bytes(caption)
    require(autosave_marker(caption)[1] is False, "Could not establish a manual-save control slot.")


def pause_manager_address(game):
    source_tree = game.parents[1]
    sites = tomllib.loads((source_tree / "game/sites/sites.toml").read_text(encoding="utf-8"))
    row = next(item for item in sites["location"] if item["name"] == "pause.manager")
    (build,) = row["builds"]
    return row["builds"][build]["data"]


def pause_types(session, pause_address):
    with closing(bridge.Bridge(session.require_live()["socket"], timeout=10, session=session)) as connection:

        def read(address, size):
            require(address and 0 < size <= 131072, "Invalid read-only pause-state range.")
            result = bridge.check(connection.request("mem_read", addr=hex(address), size=size, format="hex"))
            data = bytes.fromhex(result["data"])
            require(len(data) == size, "Incomplete read-only pause-state response.")
            return data

        pointer = int.from_bytes(read(pause_address, 8), "little")
        header = read(pointer, 16)
        count = int.from_bytes(header[:4], "little")
        table_pointer = int.from_bytes(header[8:16], "little")
        require(0 < count <= 4096, "Unexpected pause-state table size.")
        table = read(table_pointer, 32 * count)
        return [
            int.from_bytes(table[at + 8 : at + 12], "little")
            for at in range(0, len(table), 32)
            if int.from_bytes(table[at + 28 : at + 32], "little") & 0x7FFFFFFF
        ]


def launch(game, trial, profile, run, job, label, *, headless=False, env_overrides=None):
    env_file = trial / "empty.env"
    if not env_file.exists():
        env_file.write_text("", encoding="utf-8")
    wrapper = [
        sys.executable,
        "-I",
        str(ROOT / "scripts/dev.py"),
        "queue",
        "run",
        job,
        "--mode",
        "shared",
        "--desc",
        label,
        "--",
    ]
    args = [
        sys.executable,
        "-I",
        str(ROOT / "scripts/longshot_ctl.py"),
        "launch",
        str(game),
        "--profile",
        "default",
        "--run",
        str(run),
        "--data",
        str(trial / (run.name + "-data")),
        "--user",
        str(trial / (run.name + "-user")),
        "--ready",
        "play",
        "--timeout",
        "180",
        "--wrapper",
        json.dumps(wrapper),
    ]
    env = {
        "LONGSHOT_PROFILE": str(profile),
        "LONGSHOT_SET": "system/skip-title:skip_title_screen=1",
        "HOS_SYSTEM_MODS_DIR": str(ROOT / "game/mods"),
        "HOS_HEADLESS": "0",
        "HOS_AUDIO": "0",
        "HOS_ENV_FILE": str(env_file),
        # Quit needs an SDL window. Use Gamescope's private display, and prevent any
        # fallback from sending the test window or input to the desktop.
        "LONGSHOT_GAMESCOPE": "1",
        "LONGSHOT_GAMESCOPE_SIZE": "1280x720",
        "LONGSHOT_GAMESCOPE_TIMEOUT": "120",
        "DISPLAY": "",
        "WAYLAND_DISPLAY": "",
        "HOS_CONTROL_MEM": "ro",
    }
    if headless:
        args.append("--headless")
        env.update(HOS_HEADLESS="1", LONGSHOT_GAMESCOPE="0", RX_VK_SHOT_MENU="1")
    env.update(env_overrides or {})
    for name, value in env.items():
        args.extend(("--env", f"{name}={value}"))
    with (trial / f"{run.name}.launch.log").open("x", encoding="utf-8") as log:
        subprocess.run(args, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=True)
    session = bridge.Session.attach(str(run))
    try:
        meta = session.require_live()
        expected_display = "headless" if headless else "gamescope-headless"
        require(meta["display"] == expected_display, "The test game did not start on the requested private display.")
        require(Path(meta["game"]).resolve() == game.resolve(), "Wrong game folder launched.")
        require(Path(meta["game_profile"]).resolve() == profile.resolve(), "Wrong disposable profile launched.")
        return session
    except Exception:
        stop_if_running(session, run)
        raise


def key(session, name):
    session.request("menu_key", key=name, timeout=10)
    session.request("wait", event="present", frames=2, timeout=10)
    return session.request("status", timeout=10)["overlays"].get("focus")


def focus_after(session, button, expected=None):
    """Wait for the menu to report focus before sending the next input."""
    focus = key(session, button)
    deadline = time.monotonic() + 15
    while not focus or (expected and focus != expected):
        require(time.monotonic() < deadline, f"Unexpected focus after {button}. Expected {expected}, got {focus}.")
        session.request("wait", event="present", frames=3, timeout=10)
        focus = session.request("status", timeout=10)["overlays"].get("focus")


def open_save_menu(session):
    focus_after(session, "insert")
    focus_after(session, "tab_prev", "Exit")
    key(session, "confirm")


def select_save(session, action, pause_address, hold):
    # The bridge can report play while the title transition is still consuming input.
    session.request("wait", event="present", frames=90, timeout=15)
    for button in ("PLUS", "MINUS"):
        session.request("press", buttons=button, frames=6, exclusive=True, timeout=15)
        session.request("wait", event="present", frames=36, timeout=20)
        if pause_types(session, pause_address) == [game_key("GamePause")]:
            break
    else:
        raise RuntimeError("Could not open the game pause menu.")

    end = time.monotonic() + hold
    while time.monotonic() < end:
        session.request("wait", event="present", frames=30, timeout=10)
        require(pause_types(session, pause_address) == [game_key("GamePause")], "Game pause ended early.")
    open_save_menu(session)
    if action != "save":
        for _ in range(1 if action == "restart" else 2):
            key(session, "down")
        focus_after(session, "confirm", "@no")
        focus_after(session, "down", "@save")
    require(pause_types(session, pause_address) == [game_key("GamePause")], "Game pause ended before Save.")
    session.request("menu_key", key="confirm", timeout=10)


def log_of(run):
    return (run / "log.txt").read_text(encoding="utf-8", errors="replace")


def wait_for_action(session, action, timeout, pause_address):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        log = log_of(session.folder)
        require("save now: failed" not in log, "Save failed. See the local run log.")
        saved = log.find("save now: saved")
        if action == "save":
            require(pause_types(session, pause_address) == [game_key("GamePause")], "Standalone Save left pause.")
            if saved >= 0:
                press = log.find("menu: the button save pressed")
                require(0 <= press < saved, "The standalone save request did not precede its commit.")
                return
            time.sleep(0.1)
            continue
        press = log.find("menu: the button save_power pressed")
        act = log.find(f"menu: the button {action} pressed")
        if act >= 0:
            require(0 <= press < saved < act, "The power action ran without its save.")
            return
        time.sleep(0.1)
    raise RuntimeError("Timed out waiting for the power action.")


def resume_after_save(session, pause_address, timeout):
    deadline = time.monotonic() + timeout
    while session.request("status")["overlays"].get("focus") != "@no":
        require(time.monotonic() < deadline, "The Save result dialog did not open.")
        session.request("wait", event="present", frames=2)
    key(session, "confirm")
    key(session, "insert")
    require(not session.request("status")["overlays"].get("menu_open"), "The Insert menu stayed open.")
    require(pause_types(session, pause_address) == [game_key("GamePause")], "The game resumed without input.")
    session.request("press", buttons="B", frames=6, exclusive=True, timeout=15)
    while pause_types(session, pause_address):
        require(time.monotonic() < deadline, "Could not resume play after Save.")
        session.request("wait", event="present", frames=10)
    log = log_of(session.folder)
    for name in ("save_power", "quit", "restart"):
        require(f"menu: the button {name} pressed" not in log, f"Standalone Save triggered {name}.")


def loaded(session, expected_map, timeout, restart=False):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            if restart:
                log = log_of(session.folder)
                relaunched = log.partition("restart: the builder starts the game again")[2]
                closed = relaunched.partition("stop: close work done")[2]
                if "skip title: slot_" not in closed:
                    time.sleep(0.25)
                    continue
            status = session.request("status", timeout=5)
        except (bridge.Failed, OSError):
            if not restart:
                raise
        else:
            game = status.get("game") or {}
            current = status.get("map")
            if status.get("state") == "play" and current and not game.get("loading") and not game.get("event"):
                if expected_map is None or current == expected_map:
                    return current
        time.sleep(0.25)
    raise RuntimeError("The profile did not reach its saved map.")


def loaded_slot(log, slot):
    """The title menu logs a quest-relative record. Skip title logs the save folder."""
    number = int(slot[5:])
    logical = number % 6 if number < 12 else number // 2
    # The patched title graph skips Continue. Only the Continue route logs the logical record.
    prefix = "title menu: loading save slot "
    records = (line.rpartition(prefix)[2] for line in log.splitlines() if prefix in line)
    return f"skip title: {slot} is picked: the game loads it" in log and all(n == str(logical) for n in records)



def run_case(game, action, timeout, pause_address, hold, *, expanded=False):
    stamp = time.strftime("%Y%m%d-%H%M%S", time.gmtime()) + f"-{time.monotonic_ns()}"
    trial = TASK / "runs" / f"{stamp}-{action}"
    trial.mkdir(mode=0o700, parents=True, exist_ok=False)
    profile = trial / "profile"
    profile.mkdir(mode=0o700)
    mount = Path(bridge.copy_repo_save("kokiri-start", profile / "saves", repo=ROOT))
    profile_json = profile / "profile.json"
    profile_json.write_text(json.dumps({"v": 1, "name": f"Paused power {action}"}) + "\n", encoding="utf-8")
    before = inventory(mount)
    require(
        set(before) == {"slot_00"} and before["slot_00"]["auto"],
        "The repository fixture did not create one autosave slot.",
    )
    seed_manual_control(mount)
    (mount / "slot_00" / "progress.sav").touch()
    before = inventory(mount)
    require(
        set(before) == {"slot_00", "slot_01"} and before["slot_00"]["auto"] and not before["slot_01"]["auto"],
        "The disposable autosave/manual control pair is invalid.",
    )
    if expanded:
        for index in range(2, 6):
            shutil.copytree(mount / "slot_01", mount / f"slot_{index:02}")
        before = inventory(mount)
    run = trial / "run"
    session = launch(game, trial, profile, run, f"paused-power-{stamp}-{action}", f"Paused power {action}")
    try:
        require(Path(session.request("saves")["path"]).resolve() == mount.resolve(), "Wrong save mount.")
        expected_map = loaded(session, None, timeout)
        require(inventory(mount) == before, "The fixture changed before the power action.")
        select_save(session, action, pause_address, hold)
        wait_for_action(session, action, timeout, pause_address)
        if action == "save":
            resume_after_save(session, pause_address, timeout)
            loaded(session, expected_map, timeout)
        elif action == "quit":
            deadline = time.monotonic() + timeout
            while time.monotonic() < deadline:
                manifest = json.loads((run / "manifest.json").read_text(encoding="utf-8"))
                if manifest.get("state") in ("finished", "failed"):
                    break
                time.sleep(0.25)
            require(
                manifest.get("state") == "finished"
                and manifest.get("exit_code") == 0
                and "stop: close work done" in log_of(run),
                "Save and Quit did not finish cleanly.",
            )
        else:
            loaded(session, expected_map, timeout, restart=True)
    finally:
        stop_if_running(session, run)

    after = inventory(mount)
    changed = [slot for slot in set(before) | set(after) if before.get(slot) != after.get(slot)]
    require(
        len(changed) == 1 and all(after.get(k) == v for k, v in before.items() if not v["auto"]),
        "Expected one change and an intact manual save.",
    )
    slot = changed[0]
    require(not expanded or slot == "slot_12", "Expected the first expanded Normal Quest slot.")
    require(slot in after and after[slot]["auto"], "The writer did not create an autosave.")
    require(after[slot]["map"] == before["slot_00"]["map"], "The saved caption has the wrong map.")
    for name in ("caption.sav", "progress.sav"):
        require(
            after[slot]["files"][name] != before.get(slot, {}).get("files", {}).get(name), f"{name} did not change."
        )
    if action == "restart":
        restarted = log_of(run).partition("restart: the builder starts the game again")[2]
        require(loaded_slot(restarted, slot), "Restart did not load the newest autosave.")
    caption = saves.caption_layout((mount / slot / "caption.sav").read_bytes())
    require(any(ac or len(set(dc)) > 1 for dc, ac in saves.jpeg_blocks(caption["jpeg"]).values()), "Blank preview.")
    data = json.loads(profile_json.read_text(encoding="utf-8"))
    data["start_slot"] = slot
    profile_json.write_text(json.dumps(data) + "\n", encoding="utf-8")
    reload_run = trial / "reload-run"
    reload_session = launch(
        game, trial, profile, reload_run, f"paused-power-reload-{stamp}-{action}", f"Paused power {action} reload"
    )
    try:
        loaded(reload_session, expected_map, timeout)
        require(loaded_slot(log_of(reload_run), slot), "Reload selected another slot.")
        require(inventory(mount) == after, "Reload changed the saved files.")
    finally:
        stop_if_running(reload_session, reload_run)
    (trial / "result.json").write_text(
        json.dumps({"action": action, "slot": slot, "before": before, "after": after}, indent=2) + "\n"
    )
    print(f"{action} passed, {slot} reloaded and manual save unchanged. Local report in {trial}")


def stop_if_running(session, run):
    path = run / "manifest.json"
    if not path.is_file():
        return
    try:
        manifest = json.loads(path.read_text(encoding="utf-8"))
        if manifest.get("state") not in ("finished", "failed"):
            receipt = session.stop(timeout=20)
            require(
                receipt.get("state") == "finished" and receipt.get("exit_code") == 0,
                "The disposable game did not shut down cleanly.",
            )
    except bridge.Failed as exc:
        raise RuntimeError(f"Could not stop disposable run: {exc}") from None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game", type=Path, help="this checkout's built runtime game folder")
    parser.add_argument(
        "--hold",
        type=float,
        default=12,
        help="seconds to exercise a continuous game pause, e.g. 95 for the player timeout",
    )
    parser.add_argument("--expanded", action="store_true", help="fill the other stock slots with manual controls")
    parser.add_argument("--action", choices=("save", "quit", "restart", "both"), default="both")
    parser.add_argument("--timeout", type=float, default=40)
    args = parser.parse_args()
    require(shutil.which("gamescope"), "Install Gamescope to run the menu test on a private display.")
    game = args.game.resolve(strict=True)
    require(game.is_dir() and (game / "longshot-game").is_file(), "The runtime game folder is unavailable.")
    require(game.parents[1].resolve() == ROOT, "Runtime and source root must come from the same checkout.")
    require(args.timeout >= 10 and args.timeout <= 180, "Timeout must be between 10 and 180 seconds.")
    require(0 <= args.hold <= 600, "Pause duration must be between 0 and 600 seconds.")
    pause_address = pause_manager_address(game)
    (TASK / "runs").mkdir(mode=0o700, parents=True, exist_ok=True)
    actions = ("quit", "restart") if args.action == "both" else (args.action,)
    for action in actions:
        run_case(game, action, args.timeout, pause_address, args.hold, expanded=args.expanded)


if __name__ == "__main__":
    main()
