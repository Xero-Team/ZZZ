//! Tests for the window procedure in `events.rs`.

use super::hidden_titlebar_getobject_result;
use windows::Win32::{
    Foundation::{E_NOINTERFACE, LPARAM},
    UI::WindowsAndMessaging::{OBJID_CLIENT, OBJID_TITLEBAR},
};

#[test]
fn test_hidden_titlebar_suppresses_native_titlebar_getobject() {
    let sign_extended = LPARAM(OBJID_TITLEBAR.0 as isize);
    assert_eq!(
        hidden_titlebar_getobject_result(true, sign_extended),
        Some(E_NOINTERFACE.0 as isize)
    );
    assert!(hidden_titlebar_getobject_result(true, sign_extended).unwrap() < 0);

    // Some callers zero-extend the 32-bit object ID into LPARAM on 64-bit Windows.
    let zero_extended = LPARAM(OBJID_TITLEBAR.0 as u32 as isize);
    assert_eq!(
        hidden_titlebar_getobject_result(true, zero_extended),
        Some(E_NOINTERFACE.0 as isize)
    );

    // Native titlebar windows keep the system TitleBar UIA proxy.
    assert_eq!(hidden_titlebar_getobject_result(false, sign_extended), None);

    // Client-area AccessKit queries pass through untouched.
    let client_objid = LPARAM(OBJID_CLIENT.0 as isize);
    let uia_root_objid = LPARAM(-25);
    assert_eq!(hidden_titlebar_getobject_result(true, client_objid), None);
    assert_eq!(hidden_titlebar_getobject_result(true, uia_root_objid), None);
}
