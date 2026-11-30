#![allow(deprecated)]

use netcorehost::{hostfxr::Hostfxr, nethost, pdcstr};
use std::cell::Cell;
use std::sync::Arc;

mod common;

fn cause_error(hostfxr: &Hostfxr) {
    let bad_path = pdcstr!("bad.runtimeconfig.json");
    let _ = hostfxr.initialize_for_runtime_config(bad_path);
}

#[test]
#[cfg(feature = "netcore3_0")]
fn gets_called() {
    common::setup();

    let hostfxr = nethost::load_hostfxr().unwrap();
    let was_called = Arc::new(Cell::new(false));
    hostfxr.set_error_writer(Some(Box::new({
        let was_called = Arc::clone(&was_called);
        move |_| {
            was_called.set(true);
        }
    })));
    cause_error(&hostfxr);

    assert!(was_called.get());
}

#[test]
#[cfg(feature = "netcore3_0")]
fn can_be_replaced() {
    common::setup();

    let hostfxr = nethost::load_hostfxr().unwrap();

    let counter = Arc::new(Cell::new(0));
    hostfxr.set_error_writer(Some(Box::new({
        let counter = Arc::clone(&counter);
        move |_| {
            counter.set(counter.get() + 1);
        }
    })));
    cause_error(&hostfxr);
    hostfxr.set_error_writer(Some(Box::new(|_| {})));
    cause_error(&hostfxr);
    hostfxr.set_error_writer(Some(Box::new({
        let counter = Arc::clone(&counter);
        move |_| {
            counter.set(counter.get() + 10);
        }
    })));
    cause_error(&hostfxr);
    hostfxr.set_error_writer(None);
    cause_error(&hostfxr);

    assert_eq!(counter.get(), 11);
}

#[test]
#[cfg(feature = "netcore3_0")]
fn can_be_removed_from_within_itself() {
    common::setup();

    let hostfxr = nethost::load_hostfxr().unwrap();

    let counter = Arc::new(Cell::new(0));
    hostfxr.set_error_writer(Some(Box::new({
        let counter = Arc::clone(&counter);
        let hostfxr = hostfxr.clone();
        move |_| {
            counter.set(counter.get() + 1);
            hostfxr.set_error_writer(None);
        }
    })));
    cause_error(&hostfxr);
    cause_error(&hostfxr);

    assert_eq!(counter.get(), 1);
}

#[test]
#[cfg(feature = "netcore3_0")]
fn can_be_replaced_from_within_itself() {
    common::setup();

    let hostfxr = nethost::load_hostfxr().unwrap();

    let counter = Arc::new(Cell::new(0));
    hostfxr.set_error_writer(Some(Box::new({
        let counter = Arc::clone(&counter);
        let hostfxr = hostfxr.clone();
        move |_| {
            counter.set(counter.get() + 1);
            hostfxr.set_error_writer(Some(Box::new({
                let counter = Arc::clone(&counter);
                move |_| {
                    counter.set(counter.get() + 10);
                }
            })));
        }
    })));
    cause_error(&hostfxr);
    cause_error(&hostfxr);

    assert_eq!(counter.get(), 11);
}
