"""Save Reminder: watches for unsaved changes from a timer."""
import time

import operandi

unsaved_since = None


def start(kit):
    """Operandi calls this when the kit is turned on."""
    operandi.every(5.0, check, "Save Reminder")


def stop():
    """Operandi calls this when the kit is turned off. It ends the kit's
    timers by itself, so there is only our own memory to clear."""
    global unsaved_since
    unsaved_since = None


def check():
    global unsaved_since
    if not operandi.scene_file()["modified"]:
        unsaved_since = None
        operandi.panel_set("reminder", "status", "Everything is saved")
        return
    now = time.monotonic()
    if unsaved_since is None:
        unsaved_since = now
    waited = int((now - unsaved_since) // 60)
    limit = operandi.panel_get("reminder", "minutes")
    operandi.panel_set("reminder", "status", message(waited, limit))


def message(waited, limit):
    if waited >= limit:
        return f"Time to save: {waited} min of unsaved changes"
    return f"Unsaved changes for {waited} min"
