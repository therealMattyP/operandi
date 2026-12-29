"""Keeps what operandi.on tells it, for kit_changes_tests.rs."""
import operandi
heard = []
subs = {}

def start(kit):
    for kind in ("item_added", "item_changed", "item_removed", "scene_saved",
                 "scene_loaded", "tool_changed", "selection_changed",
                 "settings_changed"):
        subs[kind] = operandi.on(kind, heard.append)
    operandi.on("item_added", tries_to_edit)

refused = []
def tries_to_edit(event):
    # Posting the edit instead would work, but in a test process a post can
    # land in whichever test draws a frame next.
    try:
        operandi.run("mesh.new")
    except operandi.CommandError as e:
        refused.append(str(e))

def make():
    operandi.run("mesh.new name:Made")

def keep():
    operandi.settings.set("mine", 1)
    operandi.settings.set("speed", 3)

def listenFewer():
    for kind in list(subs):
        if kind != "item_changed":
            subs.pop(kind).close()
