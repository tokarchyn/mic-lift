import CoreGraphics
import Foundation

let arguments = CommandLine.arguments
guard arguments.count >= 3, let x = Double(arguments[1]), let y = Double(arguments[2]) else {
    print("usage: pointer <x> <y> [click]  (global points, top-left origin)")
    exit(1)
}
let point = CGPoint(x: x, y: y)
let source = CGEventSource(stateID: .hidSystemState)
func post(_ type: CGEventType) {
    CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: .left)?.post(tap: .cghidEventTap)
}
post(.mouseMoved)
if arguments.count > 3 && arguments[3] == "click" {
    usleep(150_000)
    post(.leftMouseDown)
    usleep(60_000)
    post(.leftMouseUp)
}
