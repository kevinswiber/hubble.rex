// Read --mark-poses from an explicitly named Rex test window. No pixel data
// leaves the callback. --decode uses 384 x 240 grayscale fixtures on stdin.
import AppKit
import CoreGraphics
import Foundation
import os
import ScreenCaptureKit

let width = 384, height = 240

// Find the top white bar, measure both rows using its black end guards,
// then check the opposing cells and the check byte. Never fill holes by
// prediction. Coordinates refer to the window, including any sidebar.
func decode(_ at: (Int, Int) -> UInt8) -> Int? {
    var found: Int?
    for y in 1..<(height / 2) {
        var x = 0
        while x < width {
            if at(x, y) < 170 { x += 1; continue }
            let left = x
            while x < width && at(x, y) >= 170 { x += 1 }
            let span = x - left
            guard left > 0, left < width / 2, x < width, span >= 52 else { continue }
            let side = left + span / 52
            guard at(side, y - 1) < 170 else { continue }
            var start = y
            while start < height && at(side, start) >= 170 { start += 1 }
            var bottom = start
            while bottom < height && at(side, bottom) < 170 { bottom += 1 }
            let gap = bottom - start
            guard bottom < height, gap >= 4, gap * 26 >= span, gap * 26 <= 3 * span else { continue }
            let top = (y + start - 1) / 2
            let base = bottom + (start - y - 1) / 2
            guard base < height else { continue }
            var word = 0
            var valid = true
            for i in 0..<26 {
                let column = left + (2 * i + 1) * span / 52
                let a = at(column, start + gap / 4)
                let b = at(column, start + 3 * gap / 4)
                guard at(column, top) >= 170, at(column, base) >= 170 else { valid = false; break }
                if i == 0 || i == 25 {
                    guard a <= 85 && b <= 85 else { valid = false; break }
                    continue
                }
                guard max(a, b) >= 170 && min(a, b) <= 85 else { valid = false; break }
                word = word * 2 + (a > b ? 1 : 0)
            }
            let check = ((word >> 16) * 17 + ((word >> 8) & 255) * 37) & 255
            guard valid, (word & 255) == (check ^ 0xa5) else { continue }
            if found != nil { return nil }
            found = word >> 8
        }
    }
    return found
}

final class Observer: NSObject, SCStreamOutput {
    var rows: [(UInt64, Int?)] = []
    var lastMatch: TimeInterval?
    var done = false

    func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard !done, type == .screen, buffer.isValid,
              let info = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false)
                  as? [[SCStreamFrameInfo: Any]],
              info.first?[.status] as? Int == SCFrameStatus.complete.rawValue,
              let stamp = info.first?[.displayTime] as? UInt64 else { return }
        let pose = buffer.imageBuffer.flatMap(read)
        rows.append((stamp, pose))
        if pose != nil { lastMatch = ProcessInfo.processInfo.systemUptime }
        // Stop reading if the marker disappears, including on a tab change.
        if lastMatch != nil && rows.suffix(3).allSatisfy({ $0.1 == nil }) { done = true }
    }

    private func read(_ image: CVPixelBuffer) -> Int? {
        guard CVPixelBufferGetWidth(image) == width, CVPixelBufferGetHeight(image) == height,
              CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else { return nil }
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let pixels = CVPixelBufferGetBaseAddress(image)?.assumingMemoryBound(to: UInt8.self) else { return nil }
        let stride = CVPixelBufferGetBytesPerRow(image)
        return decode { x, y in pixels[y * stride + 4 * x + 1] }
    }
}

@main struct Watch {
    @MainActor static func target(_ id: UInt32, _ name: String?) async throws -> SCWindow? {
        let list = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        let windows = list.windows.filter {
            $0.windowLayer == 0 && $0.owningApplication?.bundleIdentifier == "com.superlogical.rex"
                && $0.title?.isEmpty == false
        }
        guard windows.count == 1, let w = windows.first, w.windowID == id else { return nil }
        let front = NSWorkspace.shared.frontmostApplication?.processIdentifier
        if let name {
            guard w.title?.contains(name) == true, let pid = w.owningApplication?.processID,
                  front == pid else { return nil }
        }
        return w
    }

    static func main() async throws {
        let args = CommandLine.arguments
        if Array(args.dropFirst()) == ["--decode"] {
            let data = [UInt8](FileHandle.standardInput.readDataToEndOfFile())
            let size = width * height
            guard !data.isEmpty, data.count % size == 0 else { exit(2) }
            for start in stride(from: 0, to: data.count, by: size) {
                let pose = decode { x, y in data[start + y * width + x] }
                print(pose.map(String.init) ?? "?")
            }
            return
        }
        let check = args.count == 3 && args[2] == "--check-window"
        guard (check || args.count == 4), let id = UInt32(args[1]), CGPreflightScreenCaptureAccess() else {
            FileHandle.standardError.write(Data("Expected --decode, WINDOW_ID --check-window or WINDOW_ID 'Hubble profile NAME' SECONDS with existing screen access\n".utf8))
            exit(2)
        }
        // A command-line app may not have initialized the WindowServer
        // connection yet. SCContentFilter queries the display immediately.
        guard !NSScreen.screens.isEmpty, !CGDisplayBounds(CGMainDisplayID()).isEmpty,
              let w = try await target(id, check ? nil : args[2]),
              let pid = w.owningApplication?.processID else { exit(3) }
        let filter = SCContentFilter(desktopIndependentWindow: w)
        if check {
            print("Rex window filter ready")
            return
        }
        guard args[2].hasPrefix("Hubble profile "), args[2].count > 15,
              let seconds = Double(args[3]), (1...60).contains(seconds) else { exit(2) }
        let cfg = SCStreamConfiguration()
        cfg.width = width
        cfg.height = height
        cfg.pixelFormat = kCVPixelFormatType_32BGRA
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: 120)
        cfg.showsCursor = false
        cfg.capturesAudio = false
        cfg.queueDepth = 4
        cfg.ignoreShadowsSingleWindow = true
        let stream = SCStream(filter: filter, configuration: cfg, delegate: nil)
        let observer = Observer()
        let queue = DispatchQueue(label: "hubble.poses")
        // A window stream can continue behind another app. Use a passive
        // notification instead of polling the window list during a flight.
        let center = NSWorkspace.shared.notificationCenter
        let deactivated = OSAllocatedUnfairLock(initialState: false)
        let token = center.addObserver(forName: NSWorkspace.didDeactivateApplicationNotification,
                                       object: nil, queue: nil) { event in
            let app = event.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
            if app?.processIdentifier == pid { deactivated.withLock { $0 = true } }
        }
        defer { center.removeObserver(token) }
        try stream.addStreamOutput(observer, type: .screen, sampleHandlerQueue: queue)
        try await stream.startCapture()
        FileHandle.standardError.write(Data("ready\n".utf8))
        let start = ProcessInfo.processInfo.systemUptime
        var problem: String?
        while true {
            try await Task.sleep(nanoseconds: 50_000_000)
            if deactivated.withLock({ $0 }) {
                problem = "Rex lost focus"
                break
            }
            let now = ProcessInfo.processInfo.systemUptime
            if queue.sync(execute: {
                observer.done || now > (observer.lastMatch.map { $0 + 1 } ?? start + 4)
            }) {
                problem = "marker lost or timed out"
                break
            }
            if now >= start + seconds { break }
        }
        try await stream.stopCapture()
        if problem == nil, try await target(id, args[2]) == nil { problem = "test window changed" }
        var base = mach_timebase_info_data_t()
        mach_timebase_info(&base)
        let us = Double(base.numer) / Double(base.denom) / 1000
        print("sample_us,pose")
        for (stamp, pose) in queue.sync(execute: { observer.rows }) {
            print("\(UInt64((Double(stamp) * us).rounded())),\(pose.map(String.init) ?? "?")")
        }
        if let problem {
            FileHandle.standardError.write(Data("Partial recording: \(problem)\n".utf8))
            exit(4)
        }
    }
}
