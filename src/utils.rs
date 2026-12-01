#![cfg(unix)]

/// Utilities for configuring the alternate signal stack on Unix platforms.
///
/// Rust installs a small alternate signal stack for handling certain signals such as `SIGSEGV`.
/// When embedding or hosting the .NET CoreCLR inside Rust, this small stack may be insufficient
/// for the CLR exception-handling mechanisms. Increasing or disabling the alternate signal stack
/// may be necessary to avoid a segfault in such cases.
///
/// See <https://github.com/OpenByteDev/netcorehost/issues/38> for more details.
pub mod altstack {
    use libc::{
        MAP_ANON, MAP_FAILED, MAP_PRIVATE, PROT_READ, PROT_WRITE, SIGSTKSZ, SS_DISABLE, c_void,
        mmap, munmap, sigaltstack, stack_t,
    };
    use std::{
        io,
        mem::{ManuallyDrop, MaybeUninit},
        ptr,
    };

    // see https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/library/std/src/sys/pal/unix/stack_overflow.rs#L290
    fn default_size() -> usize {
        #[cfg(all(
            any(target_os = "linux", target_os = "android"),
            not(target_env = "uclibc")
        ))]
        #[allow(clippy::cast_possible_truncation)]
        {
            let dynamic = unsafe { libc::getauxval(libc::AT_MINSIGSTKSZ) };
            libc::SIGSTKSZ.max(dynamic as _)
        }

        #[cfg(not(all(
            any(target_os = "linux", target_os = "android"),
            not(target_env = "uclibc")
        )))]
        {
            libc::SIGSTKSZ
        }
    }

    /// Represents the desired configuration of the alternate signal stack.
    #[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
    pub enum State {
        /// Disables Rust's alternate signal stack.
        Disabled,

        /// Enables and sets the alternate signal stack to a given size in bytes.
        Enabled {
            /// Target altstack size
            size: usize,
        },
    }

    impl Default for State {
        fn default() -> Self {
            Self::Enabled {
                size: default_size(),
            }
        }
    }

    thread_local! {
        static OWNED_STACK: std::cell::Cell<Option<OwnedStack>> = const { std::cell::Cell::new(None) };
    }

    /// An anonymous read-write memory mapping, unmapped when dropped.
    struct MemoryMapping {
        ptr: *mut c_void,
        len: usize,
    }

    impl MemoryMapping {
        /// Maps `len` bytes of anonymous read-write memory.
        fn new(len: usize) -> io::Result<Self> {
            let ptr = unsafe {
                mmap(
                    ptr::null_mut(),
                    len,
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANON,
                    -1,
                    0,
                )
            };

            if ptr == MAP_FAILED {
                return Err(io::Error::last_os_error());
            }

            Ok(Self { ptr, len })
        }
    }

    impl Drop for MemoryMapping {
        fn drop(&mut self) {
            unsafe { munmap(self.ptr, self.len) };
        }
    }

    /// An alternate signal stack allocated by [`set`], unmapped when dropped.
    struct OwnedStack(ManuallyDrop<MemoryMapping>);

    impl OwnedStack {
        /// Maps a new stack of `size` bytes.
        fn new(size: usize) -> io::Result<Self> {
            Ok(Self(ManuallyDrop::new(MemoryMapping::new(size)?)))
        }
    }

    impl Drop for OwnedStack {
        fn drop(&mut self) {
            // Never unmap a stack that may still be in use; leak it instead.
            let Ok(current) = current_stack() else { return };
            // Disabling fails if a signal handler is currently running on it.
            if current.ss_sp == self.0.ptr && disable().is_err() {
                return;
            }
            unsafe { ManuallyDrop::drop(&mut self.0) };
        }
    }

    /// Configures the alternate signal stack according to the provided status.
    pub fn set(state: State) -> io::Result<()> {
        match state {
            State::Disabled => {
                disable()?;
                OWNED_STACK.with(|owned| drop(owned.take()));
            }

            State::Enabled { size } => {
                let stack = OwnedStack::new(size)?;

                let ss = stack_t {
                    ss_sp: stack.0.ptr,
                    ss_size: stack.0.len,
                    ss_flags: 0,
                };

                let result = unsafe { sigaltstack(&raw const ss, ptr::null_mut()) };
                if result != 0 {
                    return Err(io::Error::last_os_error());
                }

                // Only free the previous stack once it is no longer active.
                OWNED_STACK.with(|owned| drop(owned.replace(Some(stack))));
            }
        }

        Ok(())
    }

    /// Returns the current altstack status.
    pub fn get() -> io::Result<State> {
        let current = current_stack()?;
        let enabled = current.ss_flags & SS_DISABLE == 0;
        let state = if enabled {
            State::Enabled {
                size: current.ss_size,
            }
        } else {
            State::Disabled
        };

        Ok(state)
    }

    /// Returns the alternate signal stack currently installed for this thread.
    fn current_stack() -> io::Result<stack_t> {
        let mut current = MaybeUninit::uninit();
        let result = unsafe { sigaltstack(ptr::null(), current.as_mut_ptr()) };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(unsafe { current.assume_init() })
    }

    /// Disables the alternate signal stack of the current thread.
    fn disable() -> io::Result<()> {
        let ss = stack_t {
            ss_flags: SS_DISABLE,
            ss_sp: ptr::null_mut(),
            ss_size: SIGSTKSZ,
        };

        let result = unsafe { sigaltstack(&raw const ss, ptr::null_mut()) };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(())
    }
}
