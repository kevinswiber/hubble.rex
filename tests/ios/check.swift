@main enum Check {
    static func main() {
        for hz in [60, 120] {
            for fast in [false, true] {
                for anchored in [true, false] {
                    var clock = Schedule(anchored: anchored, fast: fast)
                    let steps = (0...hz*9).map { clock.advance(to: Double($0) / Double(hz)) }
                    precondition(steps.first == 0)
                    precondition(steps.last == (anchored ? (fast ? 360 : 270) :
                        (fast ? (hz == 60 ? 270 : 360) : hz * 9 * 3 / (hz == 60 ? 7 : 13))))
                    print(hz, fast, anchored, steps.last!)
                }
            }
        }
        var absolute = Schedule(anchored: true, fast: false)
        var reset = Schedule(anchored: false, fast: false)
        for t in [0.0, 0.033, 0.066] {
            let a = absolute.advance(to: t)
            precondition(a == reset.advance(to: t))
        }
        precondition(absolute.advance(to: 0.099) == 2)
        precondition(absolute.advance(to: 0.500) == 15)
        precondition(reset.advance(to: 0.500) == 3)
    }
}
