// Operandi Key Tester: the small helper the nightly real-key test
// (scripts/real-keys.py) uses to press real keys in the copy of Operandi
// that the test launched, and only in that copy.
//
// It is its own little app bundle, so macOS asks for the key-sending
// permission (Privacy & Security > Accessibility) for "Operandi Key
// Tester" alone, not for Terminal or the shell that launchd runs.
// scripts/nightly-real-keys.sh builds it into
// ~/Developer/Operandi-Test-Results/real-keys/ and starts it with `open`.
//
//   KeyTester check   --out FILE                  permission, lock, idle
//   KeyTester request --out FILE                  ask macOS for permission
//   KeyTester press   --out FILE --pid N KEYS...  e.g. w cmd+d cmd+shift+z
//
// Every mode writes one JSON object to FILE (`open` keeps no output).
import AppKit
import CoreGraphics
import IOKit

/// The arguments after the mode: --out, --pid, and the rest as keys.
struct Arguments {
    var out = ""
    var pid: pid_t = 0
    var keys: [String] = []
}

func parse(_ args: [String]) -> Arguments {
    var parsed = Arguments()
    var i = 0
    while i < args.count {
        switch args[i] {
        case "--out" where i + 1 < args.count:
            parsed.out = args[i + 1]
            i += 1
        case "--pid" where i + 1 < args.count:
            parsed.pid = pid_t(args[i + 1]) ?? 0
            i += 1
        default:
            parsed.keys.append(args[i])
        }
        i += 1
    }
    return parsed
}

func write(_ object: [String: Any], to path: String) {
    guard !path.isEmpty,
        let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    else { return }
    FileManager.default.createFile(atPath: path, contents: data)
}

/// Seconds since the last real keyboard or mouse input (HIDIdleTime).
/// Keys this helper posts to one process don't count as input.
func idleSeconds() -> Double {
    var iterator: io_iterator_t = 0
    guard
        IOServiceGetMatchingServices(
            kIOMainPortDefault, IOServiceMatching("IOHIDSystem"), &iterator) == KERN_SUCCESS
    else { return -1 }
    defer { IOObjectRelease(iterator) }
    let entry = IOIteratorNext(iterator)
    guard entry != 0 else { return -1 }
    defer { IOObjectRelease(entry) }
    guard
        let value = IORegistryEntryCreateCFProperty(
            entry, "HIDIdleTime" as CFString, kCFAllocatorDefault, 0)?
            .takeRetainedValue() as? NSNumber
    else { return -1 }
    return value.doubleValue / 1_000_000_000
}

/// Whether the login screen or screen lock is up.
func screenLocked() -> Bool {
    guard let session = CGSessionCopyCurrentDictionary() as? [String: Any] else { return false }
    return (session["CGSSessionScreenIsLocked"] as? Bool) ?? false
}

func frontmostPid() -> pid_t {
    NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0
}

/// macOS virtual key codes (ANSI layout) for the keys the cases use.
let keyCodes: [String: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9,
    "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "1": 18, "2": 19,
    "3": 20, "4": 21, "6": 22, "5": 23, "9": 25, "7": 26, "8": 28, "0": 29, "o": 31,
    "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46,
    "return": 36, "tab": 48, "space": 49, "delete": 51, "escape": 53,
    "left": 123, "right": 124, "down": 125, "up": 126,
]

/// "cmd+shift+z" -> the key code and its modifier flags.
func chord(_ text: String) -> (CGKeyCode, CGEventFlags)? {
    var flags: CGEventFlags = []
    var code: CGKeyCode?
    for part in text.lowercased().split(separator: "+").map(String.init) {
        switch part {
        case "cmd", "command": flags.insert(.maskCommand)
        case "shift": flags.insert(.maskShift)
        case "alt", "opt", "option": flags.insert(.maskAlternate)
        case "ctrl", "control": flags.insert(.maskControl)
        default:
            guard code == nil, let c = keyCodes[part] else { return nil }
            code = c
        }
    }
    guard let code else { return nil }
    return (code, flags)
}

/// Bring the tested app forward; true once it is the frontmost app.
func bringForward(_ pid: pid_t) -> Bool {
    guard let app = NSRunningApplication(processIdentifier: pid) else { return false }
    for _ in 0..<30 {
        if frontmostPid() == pid { return true }
        app.activate(options: [.activateAllWindows])
        RunLoop.current.run(until: Date().addingTimeInterval(0.1))
    }
    return frontmostPid() == pid
}

/// Press each chord in the tested app only (CGEvent postToPid), waiting
/// between presses so the app draws a frame for each.
func press(_ args: Arguments) -> [String: Any] {
    guard CGPreflightPostEventAccess() else { return ["ok": false, "error": "no_permission"] }
    guard args.pid > 0, NSRunningApplication(processIdentifier: args.pid) != nil else {
        return ["ok": false, "error": "no_such_app"]
    }
    let chords = args.keys.map { ($0, chord($0)) }
    if let bad = chords.first(where: { $0.1 == nil }) {
        return ["ok": false, "error": "unknown_key", "key": bad.0]
    }
    guard bringForward(args.pid) else {
        return ["ok": false, "error": "not_frontmost", "frontmost": Int(frontmostPid())]
    }
    let source = CGEventSource(stateID: .privateState)
    for (_, parsed) in chords {
        let (code, flags) = parsed!
        // Refuse rather than type into whatever came forward instead.
        guard frontmostPid() == args.pid else {
            return ["ok": false, "error": "lost_front", "frontmost": Int(frontmostPid())]
        }
        for down in [true, false] {
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)
            else { return ["ok": false, "error": "event"] }
            event.flags = flags
            event.postToPid(args.pid)
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        }
        RunLoop.current.run(until: Date().addingTimeInterval(0.25))
    }
    return ["ok": true]
}

let all = Array(CommandLine.arguments.dropFirst())
let mode = all.first ?? ""
let args = parse(Array(all.dropFirst()))
var result: [String: Any]
switch mode {
case "check":
    result = [
        "allowed": CGPreflightPostEventAccess(), "locked": screenLocked(),
        "idle": idleSeconds(), "frontmost": Int(frontmostPid()),
    ]
case "request":
    // Shows macOS's own prompt pointing at Privacy & Security; only ever
    // run by hand (scripts/nightly-real-keys.sh --grant), never at night.
    result = ["allowed": CGRequestPostEventAccess()]
case "press":
    result = press(args)
default:
    result = ["ok": false, "error": "usage: check | request | press --pid N KEYS"]
}
write(result, to: args.out)
exit(0)
