"""Check ordinary and paused Save using movement probes supplied by a local driver."""

import json
import math
from pathlib import Path
import re
import shutil
import time

import paused_power as power
from paused_power import bridge, require


def wait(session, frames):
    session.request("wait", event="present", frames=frames, timeout=20)


def write_profile(profile, slot):
    (profile / "profile.json").write_text(
        json.dumps({"v": 1, "name": "Save during movement", "start_slot": slot}), encoding="utf-8"
    )


def live_pose(state):
    return (
        bool(state.get("map")) and isinstance(state.get("pos"), (list, tuple))
        and len(state["pos"]) == 3 and all(math.isfinite(v) for v in state["pos"])
        and (state.get("life") or 0) > 0 and not state.get("event") and not state.get("loading")
    )


def verify_reload(trial, mount, slot, expected, launch, observe, standing, directions, report):
    profile = trial / "reload-profile"
    copy = profile / "saves" / "save" / bridge.SAVE_USER
    shutil.copytree(mount, copy)
    original = power.inventory(mount)
    require(power.inventory(copy) == original, "The reload copy differs from the committed save.")
    write_profile(profile, slot)
    session = launch(trial, profile, "reload")
    try:
        loaded = f"title menu: loading save slot {int(slot[5:])}"
        require(any(line.endswith(loaded) for line in power.log_of(session.folder).splitlines()), "The committed slot did not load.")
        recovery = report["reload"] = {"slot": slot, "walk": []}

        def recovered(state):
            return (
                live_pose(state) and standing(state) and not state.get("pause")
                and all(state.get(key) == expected.get(key) for key in ("map", "age", "rupees"))
            )

        deadline = time.monotonic() + 20
        while True:
            initial = recovery["initial"] = observe(session)
            if recovered(initial):
                break
            require(time.monotonic() < deadline, "The saved player did not recover to standing in the expected area.")
            wait(session, 10)
        wait(session, 60)
        start = recovery["still"] = observe(session)
        require(recovered(start) and math.dist(initial["pos"], start["pos"]) < 0.25, "The reloaded player did not stand still.")
        for x, y in directions:
            session.request("stick", stick="L", x=x, y=y, frames=20, timeout=15, exclusive=True)
            wait(session, 36)
            end = observe(session)
            recovery["walk"].append(end)
            require(live_pose(end) and end["map"] == start["map"], "Movement left the saved area or the player died.")
            if recovered(end) and math.dist(start["pos"][::2], end["pos"][::2]) > 0.25:
                wait(session, 60)
                settled = recovery["settled"] = observe(session)
                require(recovered(settled) and settled["life"] == start["life"], "The player did not settle safely after walking.")
                break
        else:
            raise RuntimeError("No movement input produced a controlled step after reload.")
    finally:
        power.stop_if_running(session, session.folder)
    require(power.inventory(copy) == original, "Reload or movement changed the committed slot inventory.")


def exercise_save(session, mount, prepare, observe, ready, standing, release, paused, pause_address, report):
    """Use the real Insert menu and verify one request and its disk publication."""
    report["setup"] = prepare(session, paused)
    hold = [power.game_key("GamePause")] if paused else []
    before = report["before"] = power.inventory(mount)
    power.open_save_menu(session)
    log_path = session.folder / "log.txt"
    offset = log_path.stat().st_size
    start = time.monotonic()
    timeline = report["timeline"] = []

    def stamp(label):
        nonlocal offset
        pose = observe(session)
        require(pose["pause"] == hold, "The game's pause state changed during Save.")
        with log_path.open("rb") as stream:
            stream.seek(offset)
            log = stream.read()
            end = log.rfind(b"\n") + 1
            offset += end
        events = re.findall(
            r"(?:menu: the button \S+ pressed|save trace: run=[^\n]+|save trace: reason=\d+ mode=\d+"
            r"|save now: [^\n]+|save slots: an autosave into slot_\d+|fs: save: published \d+ files"
            r"|fs: close [^\n]+\b(?:progress|caption)\.sav, written 1, result 1)",
            log[:end].decode(errors="replace"),
        )
        timeline.append({"label": label, "elapsed": round(time.monotonic() - start, 3), "pose": pose, "events": events})
        return pose

    def events():
        return [event for row in timeline for event in row["events"]]

    def await_event(predicate, label):
        deadline = time.monotonic() + 25
        while True:
            pose = stamp(label)
            if predicate(events()):
                return pose
            require(time.monotonic() < deadline, f"Timed out waiting for {label}.")
            wait(session, 4)

    press = stamp("confirm")
    require(live_pose(press) and ready(press), "The player left the requested movement before Save.")
    session.request("menu_key", key="confirm", timeout=10)
    expected_delay = not paused and (release is not None or not standing(press))
    answer = "save now: failed (busy)" if expected_delay else "save now: saved"
    pose = await_event(
        lambda rows: any(row == "save now: saved" or row.startswith("save now: failed") for row in rows), "feedback"
    )
    require(answer in events(), f"Unexpected Save result. Expected {answer}.")
    if expected_delay:
        require(
            power.inventory(mount) == before
            and not any(event.startswith(("fs: close", "fs: save: published")) for event in events()),
            "The delayed request had already written to disk at the warning.",
        )
        deadline = time.monotonic() + 10
        while session.request("status")["overlays"].get("focus") != "@no":
            require(time.monotonic() < deadline, "The Save result dialog did not open.")
            wait(session, 3)
        power.key(session, "confirm")
        if session.request("status")["overlays"].get("menu_open"):
            power.key(session, "insert")
        if release is not None:
            require(ready(stamp("release")), "The player recovered before release input.")
            release(session)
        pose = await_event(lambda rows: any(e.startswith("fs: save: published") for e in rows), "late publication")
        deadline = time.monotonic() + 15
        while not (live_pose(pose) and standing(pose)):
            require(time.monotonic() < deadline, "The player did not recover after the delayed Save.")
            wait(session, 6)
            pose = stamp("grounded")
    elif paused:
        require(ready(pose) and math.dist(press["pos"], pose["pos"]) < 0.05, "Paused Save moved the player.")

    rows = events()
    require([event for event in rows if event.startswith("menu: the button")] == ["menu: the button save pressed"],
            "Expected exactly one standalone Save action.")
    native = [event for event in rows if event.startswith("save trace: reason=")]
    require(native == ([] if paused else ["save trace: reason=0 mode=0"]), "Unexpected native save manager request.")
    traces = [re.match(r"save trace: run=(\d+) stage=(\S+)", event) for event in rows if event.startswith("save trace: run=")]
    stages = [match[2] for match in traces]
    require(len({match[1] for match in traces}) == 1, "Expected one traced Save request.")
    expected_stages = ["Writer", "Mapped", "refresh", "outcome=Saved"] if paused else ["Request", "Choosing"]
    if not paused:
        expected_stages += ["outcome=Failed(Busy)"] if expected_delay else ["Writer", "Mapped", "storage-complete", "outcome=Saved"]
    require([stage for stage in stages if stage in expected_stages] == expected_stages,
            "The Save request did not reach the expected stages in order.")
    require([event for event in rows if event.startswith(("save now: saved", "save now: failed"))] == [answer],
            "The request reported more than one result.")
    publishes = [index for index, event in enumerate(rows) if event.startswith("fs: save: published")]
    require(len(publishes) == 1 and ((rows.index(answer) < publishes[0]) == expected_delay),
            "The Save feedback and file publication were out of order.")
    after = report["after"] = power.inventory(mount)
    changed = {name for name in before.keys() | after.keys() if before.get(name) != after.get(name)}
    require(len(changed) == 1, "The request did not change exactly one slot.")
    (slot,) = changed
    require(after.get(slot, {}).get("auto") and before.get(slot, {"auto": True})["auto"], "Save did not use an autosave slot.")
    for name in ("caption.sav", "progress.sav"):
        require(after[slot]["files"][name] != before.get(slot, {}).get("files", {}).get(name), f"Save did not change {name}.")
        require(any(re.search(rf"[/\\]{slot}[/\\]{re.escape(name)}, written 1, result 1$", event)
                    for event in rows[:publishes[0]] if event.startswith("fs: close")), f"No completed write for {slot}/{name}.")
    report["slot"] = slot
    return slot, press if paused else pose


def run_case(trial, fixture, launch, prepare, observe, ready, standing, pause_address, *, paused,
             release=None, directions=((0, -0.8), (0.8, 0), (-0.8, 0), (0, 0.8))):
    """Run a local movement setup in a disposable profile, then reload the resulting autosave."""
    trial.mkdir(mode=0o700, parents=True)
    profile = trial / "profile"
    mount = Path(bridge.copy_repo_save(fixture, profile / "saves", repo=power.ROOT))
    require(mount.resolve() == profile.resolve() / "saves" / "save" / bridge.SAVE_USER, "Unexpected fixture mount.")
    power.seed_manual_control(mount)
    write_profile(profile, "slot_00")
    initial = power.inventory(mount)
    report = {"fixture": fixture, "paused": paused, "initial": initial}
    try:
        session = launch(trial, profile, "play")
        try:
            slot, expected = exercise_save(session, mount, prepare, observe, ready, standing, release, paused, pause_address, report)
        finally:
            power.stop_if_running(session, session.folder)
        require(power.inventory(mount) == report["after"], "The committed save changed at shutdown.")
        require(all(report["after"].get(slot) == metadata for slot, metadata in initial.items() if not metadata["auto"]),
                "A manual save changed during the trial.")
        verify_reload(trial, mount, slot, expected, launch, observe, standing, directions, report)
        report["passed"] = True
    except Exception as error:
        report["error"] = str(error)
        raise
    finally:
        (trial / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
