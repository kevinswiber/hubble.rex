struct Schedule {
    let anchored: Bool
    let fast: Bool
    private(set) var step = 0
    private(set) var deadline = 0.0

    // Time is relative to the first display-link target in this pass.
    // Return only the latest due image if a callback arrived late.
    mutating func advance(to elapsed: Double) -> Int {
        while elapsed + 1e-9 >= deadline {
            let gap = fast ? 25 : (step % 3 == 2 ? 34 : 33)
            deadline = (anchored ? deadline : elapsed) + Double(gap) / 1000
            step += 1
        }
        return step - 1
    }
}
