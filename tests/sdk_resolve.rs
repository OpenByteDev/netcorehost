use netcorehost::{hostfxr::GlobalJsonState, nethost, pdcstr, pdcstring::PdCString};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

mod common;

#[test]
#[cfg(feature = "netcore3_0")]
fn resolve_sdk() {
    let hostfxr = nethost::load_hostfxr().unwrap();

    let actual_sdks = get_sdks();
    let sdks_dir = actual_sdks
        .first()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();

    let sdk = hostfxr
        .resolve_sdk(
            &PdCString::from_os_str(sdks_dir).unwrap(),
            pdcstr!("."),
            true,
        )
        .unwrap();

    assert!(actual_sdks.contains(&sdk.sdk_dir));
}

#[test]
#[cfg(feature = "netcore3_0")]
fn resolve_sdk_with_global_json_without_version() {
    use netcorehost::hostfxr::GlobalJsonInfo;

    let hostfxr = nethost::load_hostfxr().unwrap();

    let actual_sdks = get_sdks();
    let sdks_dir = actual_sdks
        .first()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();

    let working_dir = TempDir::with_prefix("netcorehost-").unwrap();
    let global_json_path = working_dir.path().join("global.json");
    fs::write(&global_json_path, r#"{ "msbuild-sdks": {} }"#).unwrap();

    let sdk = hostfxr.resolve_sdk(
        &PdCString::from_os_str(sdks_dir).unwrap(),
        &PdCString::from_os_str(working_dir.path()).unwrap(),
        true,
    );

    let state = sdk.unwrap().global_json;
    assert_eq!(
        state,
        GlobalJsonState::Found(GlobalJsonInfo {
            path: global_json_path,
            requested_version: None
        })
    );
}

#[test]
#[cfg(feature = "netcore3_0")]
fn list_sdks() {
    let hostfxr = nethost::load_hostfxr().unwrap();

    let mut actual_sdks = get_sdks();
    let sdks_dir = actual_sdks
        .first()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();

    let mut sdks = hostfxr
        .get_available_sdks_with_dotnet_path(&PdCString::from_os_str(sdks_dir).unwrap())
        .unwrap();
    sdks.sort();
    actual_sdks.sort();
    assert_eq!(actual_sdks, sdks);
}

#[test]
#[cfg(feature = "netcore3_0")]
fn list_sdks_without_sdks() {
    let hostfxr = nethost::load_hostfxr().unwrap();

    let dotnet_dir = TempDir::with_prefix("netcorehost-").unwrap();
    let sdks = hostfxr
        .get_available_sdks_with_dotnet_path(&PdCString::from_os_str(&dotnet_dir.path()).unwrap());

    assert_eq!(sdks.unwrap(), Vec::<PathBuf>::new());
}

#[test]
#[cfg(feature = "netcore2_1")]
fn get_native_search_directories() {
    common::setup();

    let hostfxr = nethost::load_hostfxr().unwrap();
    hostfxr
        .get_native_search_directories(&common::test_dll_path())
        .unwrap();
}

fn get_sdks() -> Vec<PathBuf> {
    let sdks_output = Command::new("dotnet").arg("--list-sdks").output().unwrap();
    assert!(sdks_output.status.success());

    String::from_utf8_lossy(&sdks_output.stdout)
        .lines()
        .map(|line| {
            let (version, path) = line.split_once(' ').unwrap();
            Path::new(&path[1..(path.len() - 1)]).join(version)
        })
        .collect::<Vec<_>>()
}
