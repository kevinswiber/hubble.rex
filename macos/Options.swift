import ScreenSaver

/// What the Options sheet saves. macOS keeps it apart for each user and Mac.
struct Settings: Equatable {
    /// Two doublings each way from normal. The renderer accepts 0.05 to 4.
    static let speeds = 0.25...4.0

    var speed = 1.0
    /// Fly `seed` every time instead of a new flight.
    var repeats = false
    var seed: UInt64?

    private static let store: UserDefaults? = ScreenSaverDefaults(
        forModuleWithName: "dev.swiber.hubble.saver")

    /// The sheet can run in a different process from the flight, so ask for
    /// what's saved now.
    static func load() -> Settings {
        var settings = Settings()
        guard let store else { return settings }
        store.synchronize()
        if let speed = store.object(forKey: "speed") as? Double, speed.isFinite {
            settings.speed = min(max(speed, speeds.lowerBound), speeds.upperBound)
        }
        settings.repeats = store.bool(forKey: "repeat")
        settings.seed = store.string(forKey: "seed").flatMap(parse)
        return settings
    }

    func save() {
        guard let store = Self.store else { return }
        store.set(speed, forKey: "speed")
        store.set(repeats, forKey: "repeat")
        // A property list has no unsigned 64-bit number.
        store.set(seed.map(String.init), forKey: "seed")
        store.synchronize()
    }

    /// The seed of the last flight anyone saw, to offer in the sheet.
    static var last: UInt64? {
        get { store?.string(forKey: "last").flatMap(parse) }
        set {
            store?.set(newValue.map(String.init), forKey: "last")
            store?.synchronize()
        }
    }

    /// Zero asks the renderer for a new flight, so it can't name one.
    static func parse(_ text: String) -> UInt64? {
        UInt64(text.trimmingCharacters(in: .whitespaces)).flatMap { $0 > 0 ? $0 : nil }
    }

    /// Choose a new flight here, not in the renderer, to know its seed. Six
    /// digits are easy to read and type.
    func pick() -> UInt64 {
        (repeats ? seed : nil) ?? .random(in: 1...999_999)
    }

    func options(seed: UInt64) -> String {
        String(format: "speed=%.2f seed=", speed) + String(seed)
    }
}

/// The sheet behind the Options button in System Settings.
final class OptionsSheet: NSObject, NSTextFieldDelegate {
    let window = NSWindow(
        contentRect: .zero, styleMask: [.titled], backing: .buffered, defer: true)

    /// The slider moves in doublings, so normal speed sits in the middle.
    private let slider = NSSlider(
        value: 0, minValue: log2(Settings.speeds.lowerBound),
        maxValue: log2(Settings.speeds.upperBound), target: nil, action: nil)
    private let speed = NSTextField(labelWithString: "")
    private let fresh = NSButton(radioButtonWithTitle: "New each time", target: nil, action: nil)
    private let same = NSButton(radioButtonWithTitle: "Repeat number", target: nil, action: nil)
    private let seed = NSTextField(string: "")
    private let hint = NSTextField(labelWithString: "")
    private let ok = NSButton(title: "OK", target: nil, action: nil)
    private var settings = Settings()

    override init() {
        super.init()
        window.title = "Hubble Options"
        window.isReleasedWhenClosed = false

        slider.numberOfTickMarks = 5
        slider.setAccessibilityLabel("Speed")
        slider.widthAnchor.constraint(equalToConstant: 200).isActive = true
        speed.font = .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
        speed.widthAnchor.constraint(equalToConstant: 44).isActive = true
        seed.setAccessibilityLabel("Flight number")
        seed.delegate = self
        seed.widthAnchor.constraint(equalToConstant: 170).isActive = true
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        hint.textColor = .secondaryLabelColor
        hint.isSelectable = true

        let cancel = NSButton(title: "Cancel", target: self, action: #selector(dismiss))
        cancel.keyEquivalent = "\u{1b}"
        ok.keyEquivalent = "\r"
        for (control, action) in [
            (slider, #selector(slide)), (fresh, #selector(choose)), (same, #selector(choose)),
            (ok, #selector(accept)),
        ] as [(NSControl, Selector)] {
            control.target = self
            control.action = action
        }

        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Speed:"), row(slider, speed)],
            [NSTextField(labelWithString: "Flight:"), fresh],
            [NSGridCell.emptyContentView, row(same, seed)],
            [NSGridCell.emptyContentView, hint],
        ])
        grid.rowSpacing = 10
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.row(at: 0).rowAlignment = .none
        grid.row(at: 0).yPlacement = .center

        let buttons = row(cancel, ok)
        let content = NSView()
        for view in [grid, buttons] {
            view.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(view)
        }
        NSLayoutConstraint.activate([
            cancel.widthAnchor.constraint(equalTo: ok.widthAnchor),
            grid.topAnchor.constraint(equalTo: content.topAnchor, constant: 20),
            grid.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 20),
            grid.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -20),
            buttons.topAnchor.constraint(equalTo: grid.bottomAnchor, constant: 20),
            buttons.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -20),
            buttons.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -20),
        ])
        window.contentView = content
        window.initialFirstResponder = slider
    }

    private func row(_ views: NSView...) -> NSStackView {
        let row = NSStackView(views: views)
        row.alignment = .firstBaseline
        return row
    }

    /// Show what's saved, unless someone is already changing it.
    func fill() {
        guard window.sheetParent == nil else { return }
        settings = .load()
        slider.doubleValue = log2(settings.speed)
        fresh.state = settings.repeats ? .off : .on
        same.state = settings.repeats ? .on : .off
        seed.stringValue = settings.seed.map(String.init) ?? ""
        hint.stringValue = Settings.last.map { "The last flight was \($0)." } ?? ""
        hint.isHidden = Settings.last == nil
        update()
        window.setContentSize(window.contentView?.fittingSize ?? .zero)
    }

    private func update() {
        let shown = String(format: "%g×", settings.speed)
        speed.stringValue = shown
        slider.setAccessibilityValueDescription(shown)
        seed.isEnabled = settings.repeats
        ok.isEnabled = !settings.repeats || settings.seed != nil
    }

    @objc private func slide() {
        settings.speed = (exp2(slider.doubleValue) * 20).rounded() / 20
        update()
    }

    @objc private func choose(_ sender: NSButton) {
        // They sit in different rows, so AppKit doesn't pair them.
        settings.repeats = sender === same
        fresh.state = settings.repeats ? .off : .on
        same.state = settings.repeats ? .on : .off
        if settings.repeats, seed.stringValue.isEmpty, let last = Settings.last {
            seed.stringValue = String(last)
            settings.seed = last
        }
        update()
        if settings.repeats { window.makeFirstResponder(seed) }
    }

    func controlTextDidChange(_ notification: Notification) {
        settings.seed = Settings.parse(seed.stringValue)
        update()
    }

    @objc private func accept() {
        settings.save()
        dismiss()
    }

    @objc private func dismiss() {
        if let parent = window.sheetParent {
            parent.endSheet(window)
        } else {
            window.close()
        }
    }
}
