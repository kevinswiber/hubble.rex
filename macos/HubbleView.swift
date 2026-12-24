import QuartzCore
import ScreenSaver
import os

/// Puts the Rust field on a Metal layer that fills the screensaver's window.
@objc(HubbleView)
final class HubbleView: ScreenSaverView {
    private static let log = Logger(subsystem: "dev.swiber.hubble.saver", category: "view")
    /// Hold the camera, instead of jumping ahead, after a longer pause.
    private static let longestStep = 0.1
    /// How long the display link may be silent before the timer draws.
    private static let patience = 0.25
    /// Options from the test window, which replace the saved ones.
    private static let fixed = ProcessInfo.processInfo.environment["HUBBLE_OPTIONS"]
    /// Every view with a flight. macOS puts them all in one process.
    private static let playing = NSHashTable<HubbleView>.weakObjects()

    private let metal = CAMetalLayer()
    private var hubble: OpaquePointer?
    private var link: CADisplayLink?
    private var opened = 0.0
    private var elapsed = 0.0
    private var previous: Double?
    private var linked = 0.0
    private var tally = Tally()
    private var settings = Settings()
    private var checked = 0.0
    /// The flight's seed, until it has played long enough to be the last one.
    private var unseen: UInt64?
    private lazy var sheet = OptionsSheet()

    override init?(frame: NSRect, isPreview: Bool) {
        super.init(frame: frame, isPreview: isPreview)
        setUp()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        setUp()
    }

    private func setUp() {
        animationTimeInterval = 1 / 60
        metal.backgroundColor = .black
        wantsLayer = true
        layerContentsRedrawPolicy = .never
    }

    deinit {
        close("deinit")
    }

    override func makeBackingLayer() -> CALayer { metal }

    // MARK: The host's calls

    override func startAnimation() {
        super.startAnimation()
        open()
    }

    override func stopAnimation() {
        super.stopAnimation()
        close("stop")
    }

    /// The host's timer. The display link is steadier, so this draws only
    /// where the link doesn't run.
    override func animateOneFrame() {
        let now = CACurrentMediaTime()
        if now - linked > Self.patience {
            tally.timed += 1
            show(at: now)
        }
    }

    @objc private func tick(_ link: CADisplayLink) {
        linked = CACurrentMediaTime()
        tally.linked += 1
        show(at: link.targetTimestamp)
    }

    override var hasConfigureSheet: Bool { true }

    override var configureSheet: NSWindow? {
        sheet.fill()
        return sheet.window
    }

    // MARK: Window and size

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            close("no window")
        } else if isAnimating {
            open()
        }
    }

    override func setFrameSize(_ size: NSSize) {
        super.setFrameSize(size)
        resize()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        resize()
    }

    private var pixels: (UInt32, UInt32) {
        let size = convertToBacking(bounds).size
        return (UInt32(max(size.width.rounded(), 1)), UInt32(max(size.height.rounded(), 1)))
    }

    private func resize() {
        metal.contentsScale = window?.backingScaleFactor ?? 1
        if let hubble {
            let (width, height) = pixels
            hubble_resize(hubble, width, height)
        }
    }

    // MARK: The flight

    private func open() {
        guard hubble == nil, window != nil, bounds.width > 0, bounds.height > 0 else { return }
        metal.contentsScale = window?.backingScaleFactor ?? 1
        let (width, height) = pixels
        let start = CACurrentMediaTime()
        settings = .load()
        checked = start
        let seed = settings.pick()
        let options = Self.fixed ?? settings.options(seed: seed)
        hubble = hubble_open(Unmanaged.passUnretained(metal).toOpaque(), width, height, options)
        let took = (CACurrentMediaTime() - start) * 1e3
        Self.log.notice(
            """
            open \(width)x\(height) preview=\(self.isPreview) window \(self.window?.windowNumber ?? 0) \
            display \(self.window?.screen?.display ?? 0) \
            took \(took, format: .fixed(precision: 1)) ms, \(options, privacy: .public): \
            \(self.note, privacy: .public)
            """)
        unseen = isPreview ? nil : seed
        opened = start
        elapsed = 0
        previous = nil
        tally = Tally()
        Self.playing.add(self)
        Self.stopCovered()
        let link = displayLink(target: self, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    /// macOS can start the screensaver over a full-size view that is still
    /// playing, such as the one it opens when you choose Hubble in System
    /// Settings. You can see only the newest on each display, so stop the rest.
    private static func stopCovered() {
        let screens = NSScreen.screens
        let full = playing.allObjects.filter { view in
            view.hubble != nil && screens.contains { $0.frame.size == view.bounds.size }
        }
        let flights = full.map { (display: $0.window?.screen?.display, opened: $0.opened) }
        for index in covered(flights, on: screens.compactMap(\.display)) {
            full[index].close("covered")
        }
    }

    /// Which flights sit behind a newer one. A stopped flight stays frozen, so
    /// with several displays, stop none until every display has a flight.
    /// Until then a view may not be where its window says it is.
    static func covered(
        _ flights: [(display: CGDirectDisplayID?, opened: Double)], on displays: [CGDirectDisplayID]
    ) -> [Int] {
        let groups = Dictionary(grouping: flights.indices) { index in
            displays.count == 1 ? displays[0] : flights[index].display
        }
        guard displays.allSatisfy({ groups[$0] != nil }) else { return [] }
        return displays.flatMap { display in
            (groups[display] ?? []).sorted { flights[$0].opened > flights[$1].opened }.dropFirst()
        }
    }

    /// Stop the flight. The layer keeps the last frame.
    private func close(_ why: String) {
        link?.invalidate()
        link = nil
        guard let hubble else { return }
        report("close (\(why))")
        Self.playing.remove(self)
        hubble_close(hubble)
        self.hubble = nil
    }

    private var note: String {
        hubble.flatMap(hubble_note).map { String(cString: $0) } ?? ""
    }

    /// Once a second, start over if someone has changed the options. A flight
    /// that lasts this long is also the one the sheet offers to repeat. macOS
    /// opens others that it closes before anyone sees them.
    private func refresh(at now: Double) {
        guard hubble != nil, Self.fixed == nil, now - checked > 1 else { return }
        checked = now
        if let seed = unseen {
            Settings.last = seed
            unseen = nil
        }
        if Settings.load() != settings {
            close("options")
            open()
        }
    }

    private func show(at now: Double) {
        refresh(at: now)
        guard let hubble else { return }
        if let previous {
            elapsed += min(max(now - previous, 0), Self.longestStep)
        }
        previous = now
        let start = CACurrentMediaTime()
        let result = hubble_draw(hubble, elapsed)
        tally.count(result, from: start, to: CACurrentMediaTime())
        if result < 0 {
            Self.log.error("stopped: \(self.note, privacy: .public)")
            close("failed")
        } else if tally.span >= 10 {
            report("play")
            tally = Tally()
        }
    }

    private func report(_ event: String) {
        Self.log.notice(
            "\(event, privacy: .public) at \(self.elapsed, format: .fixed(precision: 1)) s: \(self.tally.summary, privacy: .public)"
        )
    }
}

extension NSScreen {
    fileprivate var display: CGDirectDisplayID? {
        deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID
    }
}

/// What the log says about the last ten seconds.
private struct Tally {
    var linked = 0
    var timed = 0
    private var shown = 0
    private var skipped = 0
    private var busy = 0.0
    private var longest = 0.0
    private var gap = 0.0
    private var late = 0
    private var first: Double?
    private var last: Double?

    var span: Double { (last ?? 0) - (first ?? 0) }

    mutating func count(_ result: Int32, from start: Double, to end: Double) {
        if first == nil { first = start }
        busy += end - start
        longest = max(longest, end - start)
        if let last {
            gap = max(gap, start - last)
            if start - last > 0.025 { late += 1 }
        }
        last = start
        if result > 0 { shown += 1 } else { skipped += 1 }
    }

    var summary: String {
        let frames = max(shown + skipped, 1)
        return String(
            format:
                "%d shown, %d skipped in %.1f s, %d by link, %d by timer, %.2f ms per frame, %.1f ms longest, %.1f ms longest gap, %d gaps over 25 ms",
            shown, skipped, span, linked, timed, busy / Double(frames) * 1e3, longest * 1e3,
            gap * 1e3, late)
    }
}
