use crate::clipboard::read_raw_clipboard_text;
use crate::{read_from_clipboard, write_to_clipboard};
use gpui::ClipboardItem;
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_SESSION, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

use super::username_and_password;

#[test]
fn test_read_credential_with_username() {
    assert_eq!(
        round_trip_credential(Some("alice"), b"secret"),
        ("alice".to_string(), b"secret".to_vec())
    );
}

#[test]
fn test_read_credential_without_username() {
    assert_eq!(
        round_trip_credential(None, b"secret"),
        (String::new(), b"secret".to_vec())
    );
}

fn round_trip_credential(username: Option<&str>, secret: &[u8]) -> (String, Vec<u8>) {
    let mut target_name: Vec<u16> = format!(
        "zed-test-{}-{}",
        std::process::id(),
        username.unwrap_or_default()
    )
    .encode_utf16()
    .chain(Some(0))
    .collect();
    let mut username: Vec<u16> = username
        .map(|username| username.encode_utf16().chain(Some(0)).collect())
        .unwrap_or_default();
    let mut secret = secret.to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR::from_raw(target_name.as_mut_ptr()),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_mut_ptr(),
        Persist: CRED_PERSIST_SESSION,
        UserName: if username.is_empty() {
            PWSTR::null()
        } else {
            PWSTR::from_raw(username.as_mut_ptr())
        },
        ..CREDENTIALW::default()
    };
    let target_name = PCWSTR::from_raw(target_name.as_ptr());
    // SAFETY: `credential` points at buffers that outlive the call, and its user
    // name and target name point into `Vec<u16>`s this function still owns.
    unsafe { CredWriteW(&credential, 0) }.unwrap();

    let mut credentials: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `credentials` starts null, which is what the API expects from an
    // out-parameter it replaces with an owned block.
    unsafe { CredReadW(target_name, CRED_TYPE_GENERIC, None, &mut credentials) }.unwrap();
    // SAFETY: `CredReadW` succeeded, so `credentials` points at a valid
    // `CREDENTIALW` for as long as the block below stays allocated.
    let result = unsafe { username_and_password(&*credentials) };
    // SAFETY: frees the block `CredReadW` allocated, exactly once.
    unsafe { CredFree(credentials as *const _ as _) };
    // SAFETY: `target_name` still points into the `Vec<u16>` above.
    unsafe { CredDeleteW(target_name, CRED_TYPE_GENERIC, None) }.unwrap();
    result.unwrap()
}

#[test]
fn test_clipboard() {
    let item = ClipboardItem::new_string("你好，我是张小白".to_string());
    write_to_clipboard(item.clone());
    assert_eq!(read_from_clipboard(), Some(item));

    let item = ClipboardItem::new_string("12345".to_string());
    write_to_clipboard(item.clone());
    assert_eq!(read_from_clipboard(), Some(item));

    let item = ClipboardItem::new_string_with_json_metadata("abcdef".to_string(), vec![3, 4]);
    write_to_clipboard(item.clone());
    assert_eq!(read_from_clipboard(), Some(item));

    let item = ClipboardItem::new_string_with_html(
        "plain".to_string(),
        "<p>中文 😄 &amp; &lt;&gt;</p>".to_string(),
    );
    write_to_clipboard(item.clone());
    assert_eq!(read_from_clipboard(), Some(item));

    let item = ClipboardItem::new_string_with_json_metadata("before\0after".to_string(), vec![12]);
    write_to_clipboard(item);
    assert_eq!(
        read_from_clipboard(),
        Some(ClipboardItem::new_string_with_json_metadata(
            "before after".to_string(),
            vec![12],
        )),
    );

    let item = ClipboardItem::new_string_with_json_metadata("a\nb\nc".to_string(), vec![5]);
    write_to_clipboard(item.clone());
    assert_eq!(read_raw_clipboard_text().as_deref(), Some("a\r\nb\r\nc"));
    assert_eq!(read_from_clipboard(), Some(item));

    let item = ClipboardItem::new_string_with_json_metadata("a\r\nb\nc\rd".to_string(), vec![6]);
    write_to_clipboard(item);
    assert_eq!(read_raw_clipboard_text().as_deref(), Some("a\r\nb\r\nc\rd"));
    assert_eq!(
        read_from_clipboard(),
        Some(ClipboardItem::new_string_with_json_metadata(
            "a\nb\nc\rd".to_string(),
            vec![6],
        )),
    );
}
