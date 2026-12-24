// Plays a built Hubble.saver in a window, without installing it.
//   window <Hubble.saver> [seconds] [width height]
// HUBBLE_OPTIONS="seed=101 speed=0.8" passes field settings, in place of the
// ones saved by the Options button.
import ScreenSaver

let args = CommandLine.arguments
guard args.count > 1, let bundle = Bundle(path: args[1]), bundle.load(),
    let type = bundle.principalClass as? ScreenSaverView.Type
else {
    fatalError("usage: window <Hubble.saver> [seconds] [width height]")
}
let seconds = args.count > 2 ? Double(args[2]) ?? 0 : 0
let size =
    args.count > 4
    ? NSSize(width: Double(args[3]) ?? 960, height: Double(args[4]) ?? 540)
    : NSSize(width: 960, height: 540)

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let frame = NSRect(origin: .zero, size: size)
let window = NSWindow(
    contentRect: frame, styleMask: [.titled, .closable, .resizable], backing: .buffered,
    defer: false)
window.title = "Hubble"
window.isReleasedWhenClosed = false
guard let view = type.init(frame: frame, isPreview: false) else { fatalError("no view") }
window.contentView = view

final class Options: NSObject {
    @objc func show() {
        let view = window.contentView as? ScreenSaverView
        if let sheet = view?.configureSheet { window.beginSheet(sheet) }
    }
}
let options = Options()
let button = NSTitlebarAccessoryViewController()
button.view = NSButton(title: "Options…", target: options, action: #selector(Options.show))
button.layoutAttribute = .trailing
window.addTitlebarAccessoryViewController(button)
window.center()
window.orderFrontRegardless()
print("window \(window.windowNumber)")
fflush(stdout)
view.startAnimation()
if seconds > 0 {
    Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { _ in
        view.stopAnimation()
        app.terminate(nil)
    }
}
NotificationCenter.default.addObserver(
    forName: NSWindow.willCloseNotification, object: window, queue: .main
) { _ in
    view.stopAnimation()
    app.terminate(nil)
}
app.run()
