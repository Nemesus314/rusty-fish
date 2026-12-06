//! Keeping the computer awake while the fish is running.
//!
//! Nemesus on 21 November 2026 (translated from German): "Can one actually
//! query the power mode of Windows and maybe even switch it off, or would
//! that be too much of a good thing?"
//!
//! The fish does not touch the settings of Windows: that would be too much,
//! and they would stay changed if it crashes. Windows has its own, polite way
//! for this, which video players and copy programs take as well: a program
//! says that it is working right now, and for that long the computer does not
//! go to sleep by itself. Once the program ends, no matter how, this no
//! longer holds. Nothing is changed.
//!
//! Named limits:
//! - Only falling asleep by itself, after a time without input, is prevented.
//!   Whoever closes the lid of a laptop, puts the computer to sleep by hand
//!   or lets the battery run empty stops the fish.
//! - The screen may still go off. That does not bother the fish.
//! - Only on Windows. On other systems this call does nothing.

/// Asks the system not to fall asleep by itself while this program is
/// running. Returns whether the request was accepted.
pub fn keep() -> bool {
    imp::keep()
}

#[cfg(windows)]
mod imp {
    /// The request holds until it is taken back or the thread ends.
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    /// The computer is needed. The screen is not: it may go off.
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }

    pub fn keep() -> bool {
        // The request belongs to the thread that makes it. Hence a thread of
        // its own that does nothing else and lives until the program ends.
        let (said, heard) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("keep-awake".to_owned()).spawn(move || {
            // SAFETY: the call takes only a number made of fixed flags and
            // returns the previous state; zero means refused.
            let before = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            let _ = said.send(before != 0);
            loop {
                std::thread::park();
            }
        });
        spawned.is_ok() && heard.recv().unwrap_or(false)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn keep() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(windows)]
    fn windows_accepts_the_request_to_stay_awake() {
        // Holds only while this test run lives, and changes nothing.
        assert!(super::keep());
        // A second time does no harm.
        assert!(super::keep());
    }

    #[test]
    #[cfg(not(windows))]
    fn elsewhere_the_call_does_nothing_and_says_so() {
        assert!(!super::keep());
    }
}
