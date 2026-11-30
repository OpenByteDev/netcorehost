#![allow(deprecated)]

use netcorehost::{
    nethost, pdcstr,
    pdcstring::{PdCStr, PdUChar},
};
use rusty_fork::rusty_fork_test;
use std::iter;

mod common;

rusty_fork_test! {
    #[test]
    #[cfg(feature = "netcore3_0")]
    fn run_app_with_context() {
        common::setup();

        let hostfxr = nethost::load_hostfxr().unwrap();
        let context = hostfxr
            .initialize_for_dotnet_command_line(common::test_dll_path())
            .unwrap();
        let result = context.run_app().value();
        assert_eq!(result, 42);
    }

    #[test]
    #[cfg(feature = "netcore1_0")]
    fn run_app_direct() {
        common::setup();

        let hostfxr = nethost::load_hostfxr().unwrap();
        let result = hostfxr.run_app(&common::test_dll_path());
        result.as_hosting_exit_code().unwrap();
        assert_eq!(result.value(), 42);
    }

    #[test]
    #[cfg(feature = "netcore3_0")]
    fn run_app_with_temp_args() {
        common::setup();

        // An owned argument that clears its contents when dropped, to detect it being dropped before hostfxr reads it.
        struct ClearOnDrop(Vec<PdUChar>);
        impl AsRef<PdCStr> for ClearOnDrop {
            fn as_ref(&self) -> &PdCStr {
                PdCStr::from_slice_with_nul(&self.0).unwrap()
            }
        }
        impl Drop for ClearOnDrop {
            fn drop(&mut self) {
                self.0[0] = 0;
            }
        }

        let hostfxr = nethost::load_hostfxr().unwrap();
        let arg = pdcstr!("hello").as_slice_with_nul().to_vec();
        let args = iter::once(ClearOnDrop(arg));
        let context = hostfxr
            .initialize_for_dotnet_command_line_with_args(common::test_dll_path(), args)
            .unwrap();
        assert_eq!(context.run_app().value(), 5);
    }
}
