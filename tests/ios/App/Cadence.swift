import SwiftUI
import QuartzCore

@main struct CadenceApp: App {
    var body: some Scene {
        WindowGroup { Host().preferredColorScheme(.dark) }
    }
}

struct Host: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> Probe { Probe() }
    func updateUIViewController(_ controller: Probe, context: Context) {}
}

final class Probe: UIViewController {
    private let titleLabel = UILabel()
    private let detail = UILabel()
    private let image = UIImageView()
    private let run = UIButton(type: .system)
    private let share = UIButton(type: .system)
    private let frames = (0..<45).map { index in
        UIImage(contentsOfFile: Bundle.main.path(forResource: String(index), ofType: "png",
                                                inDirectory: "Frames")!)!.preparingForDisplay()!
    }
    private var pendingRun = ProcessInfo.processInfo.environment["CADENCE_RUN_ID"].flatMap(UUID.init(uuidString:))
    private var automaticRun: UUID?
    private var link: CADisplayLink?
    private var origin: Double?
    private var pass = 0
    private var clock = Schedule(anchored: true, fast: false)
    private var last = -1
    private var report = [String]()
    private var samples = [Sample]()
    private var idle = false
    private var size = CGSize.zero
    private struct Sample {
        let pass: Int
        let elapsed, callback, target: Double
        let step: Int
        let lowPower: Bool
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 0.03, green: 0.055, blue: 0.09, alpha: 1)
        titleLabel.font = .systemFont(ofSize: 23, weight: .bold)
        titleLabel.text = "Hubble Cadence"
        titleLabel.adjustsFontSizeToFitWidth = true
        detail.font = .monospacedSystemFont(ofSize: 14, weight: .medium)
        detail.textColor = .systemMint
        detail.numberOfLines = 0
        detail.text = "Record all four passes. Keep the device still for 36 seconds."
        image.backgroundColor = .black
        image.contentMode = .scaleAspectFit
        image.image = frames[0]
        image.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        image.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        run.configuration = .filled()
        run.tintColor = .systemMint
        run.setTitle("Start", for: .normal)
        run.addTarget(self, action: #selector(toggle), for: .touchUpInside)
        share.setTitle("Share CSV", for: .normal)
        share.addTarget(self, action: #selector(shareResults), for: .touchUpInside)
        share.isEnabled = false
        let buttons = UIStackView(arrangedSubviews: [run, share])
        buttons.distribution = .fillEqually
        let stack = UIStackView(arrangedSubviews: [titleLabel, detail, image, buttons])
        stack.axis = .vertical
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)
        let guide = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: guide.leadingAnchor, constant: 16),
            stack.trailingAnchor.constraint(equalTo: guide.trailingAnchor, constant: -16),
            stack.topAnchor.constraint(equalTo: guide.topAnchor, constant: 12),
            stack.bottomAnchor.constraint(equalTo: guide.bottomAnchor, constant: -12),
            buttons.heightAnchor.constraint(equalToConstant: 46)
        ])
        NotificationCenter.default.addObserver(self, selector: #selector(interrupt),
            name: UIApplication.willResignActiveNotification, object: nil)
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard let id = pendingRun else { return }
        detail.text = "Automatic run starts in 10 seconds. Keep this window in front."
        DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
            guard let self, self.pendingRun == id,
                  self.view.window?.windowScene?.activationState == .foregroundActive else { return }
            self.automaticRun = id
            self.toggle()
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        if link != nil && view.bounds.size != size { interrupt() }
    }

    @objc private func interrupt() {
        pendingRun = nil
        if link != nil { finish(false) }
    }

    @objc private func toggle() {
        pendingRun = nil
        guard link == nil else { finish(false); return }
        idle = UIApplication.shared.isIdleTimerDisabled
        UIApplication.shared.isIdleTimerDisabled = true
        size = view.bounds.size
        report.removeAll()
        samples.removeAll(keepingCapacity: true)
        samples.reserveCapacity(5000)
        run.setTitle("Stop", for: .normal)
        share.isEnabled = false
        begin(0)
        let timer = CADisplayLink(target: self, selector: #selector(tick(_:)))
        link = timer
        timer.add(to: .main, forMode: .common)
    }

    private func begin(_ index: Int) {
        pass = index
        origin = nil
        last = -1
        image.image = frames[0]
        clock = Schedule(anchored: index < 2, fast: index % 2 == 1)
        titleLabel.text = "\(index + 1) / 4    " + (clock.anchored ? "Fixed timeline" : "Reset delay")
        detail.text = clock.fast ? "25 ms   ·   40 fps" : "33 / 33 / 34 ms   ·   30 fps"
    }

    @objc private func tick(_ timer: CADisplayLink) {
        let now = CACurrentMediaTime()
        let target = timer.targetTimestamp
        if origin == nil { origin = target }
        let t = target - origin! - 1
        guard t >= 0 else { return }
        if t >= 8 {
            let rows = samples.filter { $0.pass == pass }
            let span = rows.last.map { $0.elapsed - rows[0].elapsed } ?? 0
            let rate = span > 0 ? Double(zip(rows, rows.dropFirst()).filter { $0.step != $1.step }.count) / span : 0
            let callbacks = span > 0 ? Double(rows.count - 1) / span : 0
            let label = (clock.anchored ? "Fixed" : "Reset") + (clock.fast ? " 40" : " 30")
            report.append(label + String(format: "  %5.2f fps  %5.1f Hz", rate, callbacks))
            if pass == 3 { finish(true) } else { begin(pass + 1) }
            return
        }
        let step = clock.advance(to: t)
        if step != last {
            image.image = frames[step % frames.count]
            last = step
        }
        samples.append(Sample(pass: pass, elapsed: t, callback: now, target: target,
                              step: step, lowPower: ProcessInfo.processInfo.isLowPowerModeEnabled))
    }

    private func finish(_ complete: Bool) {
        link?.invalidate()
        link = nil
        UIApplication.shared.isIdleTimerDisabled = idle
        titleLabel.text = complete ? "Updates / callbacks" : "Interrupted"
        detail.text = complete ? report.joined(separator: "\n") : "Start again for a complete run."
        image.image = nil
        run.setTitle("Restart", for: .normal)
        share.isEnabled = complete
        if complete, let id = automaticRun {
            let file = URL.documentsDirectory.appendingPathComponent("cadence-\(id.uuidString).csv")
            do { try csvText().write(to: file, atomically: true, encoding: .utf8) }
            catch { titleLabel.text = "CSV export failed" }
        }
        automaticRun = nil
    }

    private func csvText() -> String {
        var csv = "pass,policy,target_fps,elapsed_s,callback_s,target_s,step,pose,low_power\n"
        for s in samples {
            let policy = s.pass < 2 ? "fixed" : "reset"
            let fps = s.pass % 2 == 0 ? 30 : 40
            csv += "\(s.pass+1),\(policy),\(fps),\(s.elapsed),\(s.callback),\(s.target),\(s.step),\(s.step%45),\(s.lowPower)\n"
        }
        return csv
    }

    @objc private func shareResults() {
        let csv = csvText()
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("cadence.csv")
        do { try csv.write(to: file, atomically: true, encoding: .utf8) }
        catch { titleLabel.text = "CSV export failed"; return }
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = share
        sheet.popoverPresentationController?.sourceRect = share.bounds
        present(sheet, animated: true)
    }
}
