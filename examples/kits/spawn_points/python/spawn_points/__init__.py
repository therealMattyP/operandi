"""Spawn Points: writes the kit's own items to a JSON file."""
import json

import operandi

TEAMS = ("Red", "Blue")  # in the order of the choices in kit.toml


def export(file=""):
    if not file:
        operandi.panel_set("export", "status", "Choose a file first")
        raise operandi.CommandError("Spawn Points: choose a file first")

    found = [item for item in operandi.scene_snapshot()["kit_items"]
             if item["kind"] == "spawn_points.spawn" and item["visible"]]
    rows = []
    for item in found:
        world = item["world"]  # four rows; the last one is the position
        rows.append({
            "name": item["name"],
            "team": TEAMS[item["values"]["team"]],
            "delay": item["values"]["delay"],
            "position": world[3][:3],
        })

    with open(file, "w", encoding="utf-8") as out:
        json.dump({"spawn_points": rows}, out, indent=2)
    operandi.panel_set("export", "status", f"Wrote {len(rows)} spawn points")
