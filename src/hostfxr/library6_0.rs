use derive_more::{Deref, Display, From};
use hostfxr_sys::hostfxr_dotnet_environment_info;

use crate::{
    error::{HostingError, HostingResult},
    hostfxr::Hostfxr,
    pdcstring::{PdCStr, PdCString},
};
use std::{cmp::Ordering, ffi::c_void, mem::MaybeUninit, path::PathBuf, ptr, slice};

use super::UNSUPPORTED_HOST_VERSION_ERROR_CODE;

/// Information about the current dotnet environment loaded using [Hostfxr::get_dotnet_environment_info].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvironmentInfo {
    /// Version of hostfxr used to load this info.
    pub hostfxr_version: Version,
    /// Commit hash of hostfxr used to load this info.
    pub hostfxr_commit_hash: CommitHash,
    /// Currently installed sdks, ordered by version ascending.
    pub sdks: Vec<SdkInfo>,
    /// Currently installed frameworks, ordered by name and then version ascending.
    pub frameworks: Vec<FrameworkInfo>,
}

/// A git commit hash.
#[derive(Debug, Clone, Deref, Display, From)]
pub struct CommitHash(pub String);

impl PartialEq for CommitHash {
    fn eq(&self, other: &Self) -> bool {
        self.starts_with(other.as_str()) || other.starts_with(self.as_str())
    }
}

impl Eq for CommitHash {}

impl PartialOrd for CommitHash {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CommitHash {
    fn cmp(&self, other: &Self) -> Ordering {
        // Only the common prefix is compared, consistent with `eq`.
        let len = self.len().min(other.len());
        self.as_bytes()[..len].cmp(&other.as_bytes()[..len])
    }
}

/// A version, ordered by SemVer precedence.
#[derive(Debug, Clone, PartialEq, Eq, Deref, Display, From)]
pub struct Version(pub String);

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let parse = |version: &str| semver::Version::parse(version).ok();
        parse(self)
            .cmp(&parse(other))
            .then_with(|| self.0.cmp(&other.0))
    }
}

/// A struct representing an installed sdk.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SdkInfo {
    /// The version of the sdk.
    pub version: Version,
    /// The directory containing the sdk.
    pub path: PathBuf,
}

/// A struct representing an installed framework.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameworkInfo {
    /// The name of the framework.
    pub name: String,
    /// The version of the framework.
    pub version: Version,
    /// The directory containing the framework.
    pub path: PathBuf,
}

impl Hostfxr {
    /// Loads info about the dotnet environemnt, including the version of hostfxr and installed sdks and frameworks.
    ///
    /// # Ordering
    /// SDks are ordered by version ascending and multi-level lookup locations are put before private locations - items later in the list have priority over items earlier in the list.
    /// Frameworks are ordered by name ascending followed by version ascending. Multi-level lookup locations are put before private locations.
    ///
    /// # Note
    /// This is equivalent to the info retrieved using `dotnet --info`.
    /// Which means it enumerates SDKs and frameworks from the dotnet root directory (either explicitly specified or using global install location per design).
    /// If `DOTNET_MULTILEVEL_LOOKUP` is enabled (Windows-only), and the dotnet root is specified and it's not the global install location,
    /// then it will also enumerate SDKs and frameworks from the global install location.
    #[cfg_attr(feature = "doc-cfg", doc(cfg(feature = "net6_0")))]
    pub fn get_dotnet_environment_info(&self) -> Result<EnvironmentInfo, HostingError> {
        let dotnet_root = PdCString::from_os_str(self.get_dotnet_root()).ok();
        let dotnet_root_ptr = dotnet_root.as_ref().map_or_else(ptr::null, |p| p.as_ptr());
        let mut info = MaybeUninit::<EnvironmentInfo>::uninit();
        let result = unsafe {
            self.lib.hostfxr_get_dotnet_environment_info(
                dotnet_root_ptr,
                ptr::null_mut(),
                get_dotnet_environment_info_callback,
                info.as_mut_ptr().cast(),
            )
        }
        .unwrap_or(UNSUPPORTED_HOST_VERSION_ERROR_CODE);
        HostingResult::from(result).into_result()?;
        let info = unsafe { MaybeUninit::assume_init(info) };
        Ok(info)
    }
}

/// Like [`slice::from_raw_parts`], but returns an empty slice if `ptr` is null.
unsafe fn slice_from_nullable_parts<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if ptr.is_null() {
        &[]
    } else {
        unsafe { slice::from_raw_parts(ptr, len) }
    }
}

extern "C" fn get_dotnet_environment_info_callback(
    info: *const hostfxr_dotnet_environment_info,
    result_context: *mut c_void,
) {
    let result = result_context.cast::<EnvironmentInfo>();

    let raw_info = unsafe { &*info };

    let hostfxr_version = unsafe { PdCStr::from_str_ptr(raw_info.hostfxr_version) }
        .to_string_lossy()
        .into();
    let hostfxr_commit_hash = unsafe { PdCStr::from_str_ptr(raw_info.hostfxr_commit_hash) }
        .to_string_lossy()
        .into();


    // hostfxr passes `nullptr` for `sdks` / `frameworks` if there are none, see

    // hostfxr passes `nullptr` for `sdks` / `frameworks` if there are none
    // https://github.com/dotnet/runtime/blob/7467eaa57d2056b69029fe0d4e7afb22b173c883/src/native/corehost/fxr/hostfxr.cpp#L469-L471
    let raw_sdks = unsafe { slice_from_nullable_parts(raw_info.sdks, raw_info.sdk_count) };
    let sdks = raw_sdks
        .iter()
        .map(|raw_sdk| {
            let version = unsafe { PdCStr::from_str_ptr(raw_sdk.version) }
                .to_string_lossy()
                .into();
            let path = unsafe { PdCStr::from_str_ptr(raw_sdk.path) }
                .to_os_string()
                .into();
            SdkInfo { version, path }
        })
        .collect::<Vec<_>>();

    let raw_frameworks =
        unsafe { slice_from_nullable_parts(raw_info.frameworks, raw_info.framework_count) };
    let frameworks = raw_frameworks
        .iter()
        .map(|raw_framework| {
            let name = unsafe { PdCStr::from_str_ptr(raw_framework.name) }.to_string_lossy();
            let version = unsafe { PdCStr::from_str_ptr(raw_framework.version) }
                .to_string_lossy()
                .into();
            let path = unsafe { PdCStr::from_str_ptr(raw_framework.path) }
                .to_os_string()
                .into();
            FrameworkInfo {
                name,
                version,
                path,
            }
        })
        .collect::<Vec<_>>();

    let info = EnvironmentInfo {
        hostfxr_version,
        hostfxr_commit_hash,
        sdks,
        frameworks,
    };

    unsafe { result.write(info) };
}

#[cfg(test)]
mod tests {
    use super::*;

    // hostfxr passes `nullptr` for `sdks` / `frameworks` if there are none (e.g. a runtime-only install)
    // https://github.com/dotnet/runtime/blob/7467eaa57d2056b69029fe0d4e7afb22b173c883/src/native/corehost/fxr/hostfxr.cpp#L469-L471
    #[test]
    fn callback_handles_no_sdks_and_frameworks() {
        let raw_info = hostfxr_dotnet_environment_info {
            size: std::mem::size_of::<hostfxr_dotnet_environment_info>(),
            hostfxr_version: crate::pdcstr!("10.0.0").as_ptr(),
            hostfxr_commit_hash: crate::pdcstr!("abc").as_ptr(),
            sdk_count: 0,
            sdks: ptr::null(),
            framework_count: 0,
            frameworks: ptr::null(),
        };
        let mut info = MaybeUninit::<EnvironmentInfo>::uninit();
        get_dotnet_environment_info_callback(&raw const raw_info, info.as_mut_ptr().cast());
        let info = unsafe { info.assume_init() };

        assert_eq!(info.sdks, Vec::new());
        assert_eq!(info.frameworks, Vec::new());
    }
}
