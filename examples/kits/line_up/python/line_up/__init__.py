"""Line Up: puts the selected items in an evenly spaced row."""
import operandi

CHANNELS = ("pos.X", "pos.Y", "pos.Z")


def arrange(axis="0", gap="1.0"):
    # Every argument arrives as text, whether a panel or a person sent it.
    axis = int(axis)
    gap = float(gap)

    chosen = [item for item in operandi.items() if item["selected"]]
    if len(chosen) < 2:
        operandi.panel_set("row", "status", "Select two or more items")
        raise operandi.CommandError("Line Up: select two or more items")

    first = operandi.item_get(chosen[0]["id"])
    start = first["transform"]["translation"][axis]
    for place, item in enumerate(chosen):
        operandi.set_channel(item["id"], CHANNELS[axis], start + place * gap)

    operandi.panel_set("row", "status", f"Lined up {len(chosen)} items")
