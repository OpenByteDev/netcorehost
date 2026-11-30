use crate::{
    dlopen2::wrapper::Container,
    error::{HostingError, HostingResult},
    pdcstring::PdCString,
};
use derive_more::From;
use const_format::concatcp;
use std::{
    env::consts::{DLL_PREFIX, DLL_SUFFIX, EXE_SUFFIX},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) type HostfxrLibrary = Container<crate::bindings::hostfxr::wrapper_option::Hostfxr>;
pub(crate) type SharedHostfxrLibrary = Arc<HostfxrLibrary>;
#[allow(unused, clippy::cast_possible_wrap)]
pub(crate) const UNSUPPORTED_HOST_VERSION_ERROR_CODE: i32 =
    HostingError::HostApiUnsupportedVersion.value() as i32;

/// A struct representing a loaded hostfxr library.
#[derive(Clone, From)]
pub struct Hostfxr {
    /// The underlying hostfxr library.
    pub lib: SharedHostfxrLibrary,
    pub(crate) dotnet_exe: PdCString,
}

const CORECLR_FILE_NAME: &str = concatcp!(DLL_PREFIX, "coreclr", DLL_SUFFIX);
const DOTNET_EXE_FILE_NAME: &str = concatcp!("dotnet", EXE_SUFFIX);

/// Port of hostfxr's `get_dotnet_root_from_fxr_path`:
/// <https://github.com/dotnet/runtime/blob/7467eaa57d2056b69029fe0d4e7afb22b173c883/src/native/corehost/hostmisc/utils.cpp#L380-L390>
fn find_dotnet_root_from_fxr_path(fxr_path: impl AsRef<Path>) -> PathBuf {
    let fxr_dir = fxr_path.as_ref().parent().unwrap_or(Path::new(""));
    // If coreclr exists next to hostfxr, assume everything is local (e.g. self-contained)
    if fxr_dir.join(CORECLR_FILE_NAME).exists() {
        return fxr_dir.to_path_buf();
    }
    // Path to hostfxr is: <dotnet_root>/host/fxr/<version>/<hostfxr_file>
    fxr_dir
        .ancestors()
        .nth(3)
        .unwrap_or(Path::new(""))
        .to_path_buf()
}

fn find_dotnet_bin_from_fxr_path(hostfxr_path: impl AsRef<Path>) -> PathBuf {
    find_dotnet_root_from_fxr_path(hostfxr_path).join(DOTNET_EXE_FILE_NAME)
}

impl Hostfxr {
    /// Loads the hostfxr library from the given path.
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, crate::dlopen2::Error> {
        let path = path.as_ref();
        let lib = SharedHostfxrLibrary::new(unsafe { Container::load(path) }?);

        // Some APIs of hostfxr.dll require a path to the dotnet executable, so we try to locate it here based on the hostfxr path.
        let dotnet_exe = PdCString::from_os_str(find_dotnet_bin_from_fxr_path(path)).unwrap();

        Ok(Self { lib, dotnet_exe })
    }

    /// Locates the hostfxr library using [`nethost`](crate::nethost) and loads it.
    #[cfg(feature = "nethost")]
    pub fn load_with_nethost() -> Result<Self, crate::nethost::LoadHostfxrError> {
        crate::nethost::load_hostfxr()
    }

    /// Returns the path to the dotnet root.
    #[must_use]
    pub fn get_dotnet_root(&self) -> PathBuf {
        self.get_dotnet_exe().parent().unwrap().to_owned()
    }

    /// Returns the path to the dotnet executable of the same installation as hostfxr.
    #[must_use]
    pub fn get_dotnet_exe(&self) -> PathBuf {
        self.dotnet_exe.to_os_string().into()
    }
}

/// Either the exit code of the app if it ran successful, otherwise the error from the hosting components.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppOrHostingResult(i32);

impl AppOrHostingResult {
    /// Gets the raw value of the result.
    #[must_use]
    pub const fn value(&self) -> i32 {
        self.0
    }

    /// Converts the result to an hosting exit code.
    pub fn as_hosting_exit_code(self) -> HostingResult {
        HostingResult::from(self.0)
    }
}

impl From<AppOrHostingResult> for i32 {
    fn from(code: AppOrHostingResult) -> Self {
        code.value()
    }
}

impl From<i32> for AppOrHostingResult {
    fn from(code: i32) -> Self {
        Self(code)
    }
}
