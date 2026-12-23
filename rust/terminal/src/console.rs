//! Preserve the console modes inherited from the launching program. On Windows
//! disabling raw mode turns echo, line editing and processed input back on even
//! if only some were enabled. ANSI commands can also change the output mode.
use crossterm_winapi::{ConsoleMode, Handle};
use std::io;

pub(super) struct Modes {
    input: ConsoleMode,
    output: ConsoleMode,
    input_flags: u32,
    output_flags: u32,
}

impl Modes {
    pub(super) fn save() -> io::Result<Self> {
        let input = ConsoleMode::from(Handle::current_in_handle()?);
        let output = ConsoleMode::from(Handle::current_out_handle()?);
        Ok(Self {
            input_flags: input.mode()?,
            output_flags: output.mode()?,
            input,
            output,
        })
    }

    pub(super) fn enable_vt(&self) -> io::Result<()> {
        // Crossterm enables VT once per process. After restoring the flags, a
        // subsequent run in the same process must be able to enable it again.
        const PROCESSED_OUTPUT: u32 = 0x0001;
        const VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
        let flags = self.output_flags | PROCESSED_OUTPUT | VIRTUAL_TERMINAL_PROCESSING;
        if flags != self.output_flags {
            self.output.set_mode(flags)?;
        }
        Ok(())
    }

    pub(super) fn restore(&self) -> io::Result<()> {
        let input = self.input.set_mode(self.input_flags);
        let output = self.output.set_mode(self.output_flags);
        input.and(output)
    }
}
