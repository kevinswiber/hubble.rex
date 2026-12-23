// Print the chip's GPU energy counter, which needs no administrator rights.
//
//   swiftc -O -o gpu-energy tests/gpu_energy.swift -lIOReport
//
// Each line on stdin prints one reading: the Mach time and the counter in nanojoules. The counter
// covers every program that draws. It comes from IOReport, which powermetrics reads too. IOReport
// is private, so a later macOS may change it. The CPU channels beside it don't move for a
// program without those rights, so we don't print them.
import Foundation

@_silgen_name("IOReportCopyChannelsInGroup")
func IOReportCopyChannelsInGroup(
    _ group: CFString?, _ subgroup: CFString?, _ a: UInt64, _ b: UInt64, _ c: UInt64
) -> Unmanaged<CFMutableDictionary>?
@_silgen_name("IOReportCreateSubscription")
func IOReportCreateSubscription(
    _ allocator: UnsafeRawPointer?, _ channels: CFMutableDictionary,
    _ subscribed: UnsafeMutablePointer<Unmanaged<CFMutableDictionary>?>, _ id: UInt64,
    _ options: CFTypeRef?
) -> OpaquePointer?
@_silgen_name("IOReportCreateSamples")
func IOReportCreateSamples(
    _ subscription: OpaquePointer?, _ channels: CFMutableDictionary?, _ options: CFTypeRef?
) -> Unmanaged<CFDictionary>?
@_silgen_name("IOReportChannelGetChannelName")
func IOReportChannelGetChannelName(_ channel: CFDictionary) -> Unmanaged<CFString>?
@_silgen_name("IOReportChannelGetUnitLabel")
func IOReportChannelGetUnitLabel(_ channel: CFDictionary) -> Unmanaged<CFString>?
@_silgen_name("IOReportSimpleGetIntegerValue")
func IOReportSimpleGetIntegerValue(_ channel: CFDictionary, _ index: Int32) -> Int64

func fail(_ why: String) -> Never {
    FileHandle.standardError.write((why + "\n").data(using: .utf8)!)
    exit(1)
}

guard
    let channels = IOReportCopyChannelsInGroup("Energy Model" as CFString, nil, 0, 0, 0)?
        .takeRetainedValue()
else { fail("IOReport has no Energy Model group") }
var subscribed: Unmanaged<CFMutableDictionary>?
guard let subscription = IOReportCreateSubscription(nil, channels, &subscribed, 0, nil) else {
    fail("IOReport refused the subscription")
}

func nanojoules() -> Int64? {
    guard
        let sample = IOReportCreateSamples(subscription, subscribed?.takeUnretainedValue(), nil)?
            .takeRetainedValue()
    else { return nil }
    // IOReport caches on these dictionaries, so they must stay the objects it made.
    guard let list = (sample as NSDictionary).object(forKey: "IOReportChannels") as? NSArray else {
        return nil
    }
    for index in 0..<list.count {
        let channel = unsafeBitCast(list.object(at: index) as AnyObject, to: CFDictionary.self)
        let name = IOReportChannelGetChannelName(channel)?.takeUnretainedValue() as String?
        if name != "GPU Energy" { continue }
        // The group also has a GPU channel in millijoules, so check this one's unit.
        let unit = IOReportChannelGetUnitLabel(channel)?.takeUnretainedValue() as String?
        guard unit == "nJ" else { fail("GPU Energy is in \(unit ?? "no unit"), not nJ") }
        return IOReportSimpleGetIntegerValue(channel, 0)
    }
    return nil
}

setvbuf(stdout, nil, _IOLBF, 0)
while readLine() != nil {
    guard let energy = nanojoules() else { fail("IOReport has no GPU Energy channel") }
    print("\(mach_absolute_time()) \(energy)")
}
