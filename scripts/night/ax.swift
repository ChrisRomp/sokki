// Finds elements in an app's window by their accessible label and clicks
// them with real mouse events, types real keys, or reads a field's value:
// for night tests that drive Sokki Test's window the way a person does.
// Usage:
//   ax <pid> wait <label> [seconds]   exit 0 once an element with the label shows
//   ax <pid> click <label>            mouse click at the element's middle
//   ax <pid> value <label>            prints the element's value (a text field)
//   ax <pid> gone <label> [seconds]   exit 0 once no element has the label
//   ax <pid> press <label> [seconds]  presses the element through Accessibility:
//                                     no mouse, the window stays where it is
//   ax <pid> set <label> <text>       sets a text field's value, no keyboard
//   ax <pid> close <label> [seconds]  closes the window that holds the label with
//                                     its close button, through Accessibility
//   ax <pid> dump                     prints every label in the window (debugging)
//   ax <pid> winsize                  prints the first window's width and height
//   ax <pid> resize <w> <h>           resizes the first window, no mouse
//   ax type <text>                    types the text into the focused field
//   ax key escape|return|selectall    one key (selectall: Cmd+A)
//   ax key ctrl-opt-e|cmd-h           ⌃⌥E (the dictionary pill's Bearbeiten), ⌘H (hide the app)
//   ax focused                        prints the front app's bundle id, the focused field's
//                                     value and its selected text, tab-separated
// A label matches an element's title, description or value, exactly; with
// a trailing "*" it matches as a prefix; "in:Marker|Label" looks only in the
// window that holds Marker; "AXCheckBox=Label" also needs the role. click, type and key move the real
// mouse and keyboard: run those ONLY when nobody uses the Mac (night run).
// press and set work in the background, also while Robin works. Needs
// Accessibility for the caller.
import AppKit
import ApplicationServices
import Foundation

func fail(_ s: String) -> Never {
    FileHandle.standardError.write((s + "\n").data(using: .utf8)!)
    exit(1)
}

func attr(_ e: AXUIElement, _ name: String) -> AnyObject? {
    var v: AnyObject?
    return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}

func labels(_ e: AXUIElement) -> [String] {
    [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute]
        .compactMap { attr(e, $0) as? String }
        .filter { !$0.isEmpty }
}

func matches(_ e: AXUIElement, _ label: String) -> Bool {
    // "AXCheckBox=Label": only an element of that role (a row's title and
    // its switch often share the label, and the title comes first).
    if label.hasPrefix("AX"), let eq = label.firstIndex(of: "=") {
        let role = String(label[..<eq])
        guard (attr(e, kAXRoleAttribute) as? String) == role else { return false }
        return matches(e, String(label[label.index(after: eq)...]))
    }
    if label.hasSuffix("*") {
        let p = String(label.dropLast())
        return labels(e).contains { $0.hasPrefix(p) }
    }
    return labels(e).contains(label)
}

func find(_ pid: pid_t, _ label: String) -> AXUIElement? {
    let app = AXUIElementCreateApplication(pid)
    var windows = (attr(app, kAXWindowsAttribute) as? [AXUIElement]) ?? []
    var label = label
    // "in:Marker|Label": only in the window that holds an element labelled
    // Marker (the row top right and the main window can have the same
    // button).
    if label.hasPrefix("in:"), let bar = label.firstIndex(of: "|") {
        let marker = String(label[label.index(label.startIndex, offsetBy: 3)..<bar])
        label = String(label[label.index(after: bar)...])
        windows = windows.filter { findIn([$0], marker) != nil }
    }
    return findIn(windows, label)
}

func findIn(_ roots: [AXUIElement], _ label: String) -> AXUIElement? {
    var queue: [(AXUIElement, Int)] = roots.map { ($0, 0) }
    var seen = 0
    while !queue.isEmpty && seen < 20_000 {
        let (e, depth) = queue.removeFirst()
        seen += 1
        if matches(e, label) { return e }
        if depth < 60, let kids = attr(e, kAXChildrenAttribute) as? [AXUIElement] {
            queue.append(contentsOf: kids.map { ($0, depth + 1) })
        }
    }
    return nil
}

func frame(_ e: AXUIElement) -> CGRect? {
    guard let p = attr(e, kAXPositionAttribute), let s = attr(e, kAXSizeAttribute) else { return nil }
    var point = CGPoint.zero, size = CGSize.zero
    AXValueGetValue(p as! AXValue, .cgPoint, &point)
    AXValueGetValue(s as! AXValue, .cgSize, &size)
    return CGRect(origin: point, size: size)
}

let src = CGEventSource(stateID: .hidSystemState)

func click(_ at: CGPoint) {
    for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: at, mouseButton: .left)?
            .post(tap: .cghidEventTap)
        usleep(60_000)
    }
}

func key(_ code: CGKeyCode, flags: CGEventFlags = []) {
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: src, virtualKey: code, keyDown: down)!
        e.flags = flags
        e.post(tap: .cghidEventTap)
        usleep(40_000)
    }
}

func type(_ text: String) {
    for ch in text.utf16 {
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: down)!
            var c = ch
            e.keyboardSetUnicodeString(stringLength: 1, unicodeString: &c)
            e.post(tap: .cghidEventTap)
        }
        usleep(40_000)
    }
}

func waitFor(_ pid: pid_t, _ label: String, _ secs: Double, present: Bool) -> Bool {
    let end = Date().addingTimeInterval(secs)
    repeat {
        if (find(pid, label) != nil) == present { return true }
        usleep(250_000)
    } while Date() < end
    return false
}

var args = Array(CommandLine.arguments.dropFirst())
guard AXIsProcessTrusted() else { fail("no Accessibility permission for this process") }
if args.first == "type", args.count == 2 { type(args[1]); exit(0) }
if args.first == "key", args.count == 2 {
    switch args[1] {
    case "escape": key(53)
    case "return": key(36)
    case "selectall": key(0, flags: .maskCommand)
    case "ctrl-opt-e": key(14, flags: [.maskControl, .maskAlternate])
    case "cmd-h": key(4, flags: .maskCommand)
    default: fail("unknown key \(args[1])")
    }
    exit(0)
}
if args.first == "focused" {
    let front = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""
    let sys = AXUIElementCreateSystemWide()
    var value = "", selected = ""
    if let f = attr(sys, kAXFocusedUIElementAttribute) {
        let el = f as! AXUIElement
        value = (attr(el, kAXValueAttribute) as? String) ?? ""
        selected = (attr(el, kAXSelectedTextAttribute) as? String) ?? ""
    }
    print("\(front)\t\(value)\t\(selected)")
    exit(0)
}
func firstWindow(_ pid: pid_t) -> AXUIElement {
    let app = AXUIElementCreateApplication(pid)
    guard let w = (attr(app, kAXWindowsAttribute) as? [AXUIElement])?.first else { fail("no window") }
    return w
}
if args.count == 2, args[1] == "winsize", let pid = pid_t(args[0]) {
    guard let f = frame(firstWindow(pid)) else { fail("no frame") }
    print("\(Int(f.width.rounded())) \(Int(f.height.rounded()))")
    exit(0)
}
if args.count == 4, args[1] == "resize", let pid = pid_t(args[0]),
   let w = Double(args[2]), let h = Double(args[3]) {
    var size = CGSize(width: w, height: h)
    let v = AXValueCreate(.cgSize, &size)!
    let r = AXUIElementSetAttributeValue(firstWindow(pid), kAXSizeAttribute as CFString, v)
    if r != .success { fail("could not resize: \(r.rawValue)") }
    exit(0)
}
if args.count == 2, args[1] == "dump" { args.append("") }
guard args.count >= 3, let pid = pid_t(args[0]) else { fail("usage: see the top of ax.swift") }
let (cmd, label) = (args[1], args[2])
let secs = args.count > 3 ? Double(args[3]) ?? 10 : 10
switch cmd {
case "wait":
    exit(waitFor(pid, label, secs, present: true) ? 0 : 1)
case "gone":
    exit(waitFor(pid, label, secs, present: false) ? 0 : 1)
case "click":
    guard waitFor(pid, label, secs, present: true), let e = find(pid, label), let f = frame(e) else {
        fail("not found: \(label)")
    }
    NSRunningApplication(processIdentifier: pid)?.activate()
    usleep(300_000)
    click(CGPoint(x: f.midX, y: f.midY))
case "press":
    // The page may still be drawing: retry until pressed or out of time.
    let end = Date().addingTimeInterval(secs)
    var last = "not found"
    repeat {
        if let e = find(pid, label) {
            let r = AXUIElementPerformAction(e, kAXPressAction as CFString)
            if r == .success { exit(0) }
            last = "AX error \(r.rawValue)"
        }
        usleep(250_000)
    } while Date() < end
    fail("could not press \(label): \(last)")
case "close":
    // The window that holds `label`, by its own close button (a person's
    // click on the red dot; Sokki hides the window, the app goes on).
    guard waitFor(pid, label, secs, present: true) else { fail("not found: \(label)") }
    let app = AXUIElementCreateApplication(pid)
    let wins = ((attr(app, kAXWindowsAttribute) as? [AXUIElement]) ?? []).filter { findIn([$0], label) != nil }
    guard let w = wins.first else { fail("no window holds \(label)") }
    if let b = attr(w, kAXCloseButtonAttribute) {
        let r = AXUIElementPerformAction(b as! AXUIElement, kAXPressAction as CFString)
        if r == .success { exit(0) }
        fail("could not press the close button: \(r.rawValue)")
    }
    fail("the window has no close button")
case "set":
    guard args.count == 4 else { fail("usage: ax <pid> set <label> <text>") }
    guard waitFor(pid, label, 5, present: true), let e = find(pid, label) else {
        fail("not found: \(label)")
    }
    AXUIElementSetAttributeValue(e, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    let r = AXUIElementSetAttributeValue(e, kAXValueAttribute as CFString, args[3] as CFString)
    if r != .success { fail("could not set \(label): \(r.rawValue)") }
case "dump":
    let app = AXUIElementCreateApplication(pid)
    var queue: [AXUIElement] = (attr(app, kAXWindowsAttribute) as? [AXUIElement]) ?? []
    print("windows: \(queue.count)")
    var seen = 0
    while !queue.isEmpty && seen < 20_000 {
        let e = queue.removeFirst()
        seen += 1
        let l = labels(e)
        if !l.isEmpty { print("\((attr(e, kAXRoleAttribute) as? String) ?? "?")\t\(l.joined(separator: " | "))") }
        if let kids = attr(e, kAXChildrenAttribute) as? [AXUIElement] { queue.append(contentsOf: kids) }
    }
case "value":
    guard let e = find(pid, label) else { fail("not found: \(label)") }
    // A text field's text, or a checkbox's or switch's 0/1.
    let v = attr(e, kAXValueAttribute)
    if let text = v as? String { print(text) } else if let n = v as? NSNumber { print(n.intValue) } else { print("") }
default:
    fail("unknown command \(cmd)")
}
