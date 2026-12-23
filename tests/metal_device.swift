// What does Metal cost in memory with no wgpu?
//
//     swiftc -O -o metal-device tests/metal_device.swift
//     /usr/bin/time -l ./metal-device 4096 clear fill
//
// The number is how many command buffers the queue may hold. wgpu asks for
// 4096. Each word after it runs one command buffer and waits for it:
//
//     empty    commits it with nothing in it
//     fill     fills a 4 KB buffer, which is a copy pass
//     clear    clears a 64-pixel target, which is a render pass
//     read     clears a target the CPU shares and reads a pixel back from it
//              with no copy pass
//
// Three more words do no GPU work of their own:
//
//     hold     sleeps ten seconds, so `footprint` can read the process
//     pace=N   repeats the passes before it 60 times a second for N seconds,
//              and prints how many rounds it ran in each second
//     drop     releases the queue and makes a new one on the same device, and
//              says whether the old one is gone. `pace` then repeats only the
//              passes that come after it
import Foundation
import Metal

var words = Array(CommandLine.arguments.dropFirst())
var count = 64
if let first = words.first, let number = Int(first) {
    count = number
    words.removeFirst()
}
guard let device = MTLCreateSystemDefaultDevice() else { fatalError("no Metal device") }

func makeQueue() -> MTLCommandQueue {
    guard let queue = device.makeCommandQueue(maxCommandBufferCount: count) else {
        fatalError("no command queue")
    }
    return queue
}

// The pools let `drop` release the queue at once. Without them a command
// buffer that is waiting to be freed would keep its queue alive.
var queue = autoreleasepool { makeQueue() }

func run(_ word: String) {
    guard let buffer = queue.makeCommandBuffer() else { fatalError("no command buffer") }
    var shared: MTLTexture?
    switch word {
    case "empty":
        break
    case "fill":
        guard let target = device.makeBuffer(length: 4096, options: .storageModePrivate),
            let copy = buffer.makeBlitCommandEncoder()
        else { fatalError("no copy pass") }
        copy.fill(buffer: target, range: 0..<4096, value: 1)
        copy.endEncoding()
    case "clear", "read":
        let texture = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm, width: 64, height: 64, mipmapped: false)
        texture.usage = .renderTarget
        texture.storageMode = word == "read" ? .shared : .private
        guard let target = device.makeTexture(descriptor: texture) else {
            fatalError("no target")
        }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 1, green: 0, blue: 1, alpha: 1)
        pass.colorAttachments[0].storeAction = .store
        guard let render = buffer.makeRenderCommandEncoder(descriptor: pass) else {
            fatalError("no render pass")
        }
        render.endEncoding()
        shared = word == "read" ? target : nil
    default:
        fatalError("unknown word \(word)")
    }
    buffer.commit()
    buffer.waitUntilCompleted()
    if let error = buffer.error { fatalError("\(error)") }
    if let target = shared {
        var pixel = [UInt8](repeating: 0, count: 4)
        target.getBytes(
            &pixel, bytesPerRow: 4, from: MTLRegionMake2D(0, 0, 1, 1), mipmapLevel: 0)
        if pixel != [255, 0, 255, 255] { fatalError("read \(pixel), not the cleared color") }
    }
}

func say(_ line: String) {
    print(line)
    fflush(stdout)
}

var passes: [String] = []
for word in words {
    if word == "hold" {
        say("pid \(getpid())")
        sleep(10)
    } else if word.hasPrefix("pace="), let seconds = Double(word.dropFirst(5)) {
        say("pid \(getpid())")
        let start = Date()
        var due = start
        var second = 0
        var rounds = 0
        while true {
            let elapsed = Date().timeIntervalSince(start)
            if elapsed >= seconds { break }
            if Int(elapsed) > second {
                say("second \(second): \(rounds) rounds")
                second = Int(elapsed)
                rounds = 0
            }
            for pass in passes { autoreleasepool { run(pass) } }
            rounds += 1
            due = due.addingTimeInterval(1.0 / 60.0)
            let wait = due.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else { due = Date() }
        }
        say("second \(second): \(rounds) rounds")
    } else if word == "drop" {
        weak var old: MTLCommandQueue?
        autoreleasepool {
            old = queue
            queue = makeQueue()
        }
        passes = []
        say("the first queue is \(old == nil ? "released" : "still alive")")
    } else {
        autoreleasepool { run(word) }
        passes.append(word)
    }
}
withExtendedLifetime(queue) {}
