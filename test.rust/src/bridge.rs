//! Ponte FFI entre o Rust e o bridge C++/Qt (`cpp/bridge.h`, `cpp/bridge.cpp`).
#![allow(non_snake_case)]

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

#[repr(C)]
pub struct RustValue {
    pub ty: c_int,
    pub int_val: c_int,
    pub str_val: *mut c_char,
}

#[repr(C)]
pub struct RustResult {
    pub first: *mut c_char,
    pub second: *mut c_char,
}

impl RustValue {
    pub fn null() -> Self {
        Self { ty: 0, int_val: 0, str_val: std::ptr::null_mut() }
    }
    pub fn string(value: impl Into<String>) -> Self {
        Self { ty: 1, int_val: 0, str_val: into_c_string(&value.into()) }
    }
    pub fn int(value: i32) -> Self {
        Self { ty: 2, int_val: value, str_val: std::ptr::null_mut() }
    }
    pub fn bool(value: bool) -> Self {
        Self { ty: 3, int_val: i32::from(value), str_val: std::ptr::null_mut() }
    }
}

pub fn result(first: &str, second: &str) -> RustResult {
    RustResult { first: into_c_string(first), second: into_c_string(second) }
}

pub fn into_c_string(value: &str) -> *mut c_char {
    let clean = value.replace('\0', "");
    CString::new(clean).unwrap_or_else(|_| CString::new("").unwrap()).into_raw()
}

/// # Safety
/// `ptr` deve ter sido alocado por `into_c_string` e não pode ser usado depois.
pub unsafe fn take_c_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let result = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    drop(CString::from_raw(ptr as *mut c_char));
    result
}

/// # Safety
/// `ptr` deve apontar para uma string C válida e terminada em NUL.
pub unsafe fn read_c_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

extern "C" {
    pub fn qt_post_ui_event(kind: c_int, a: c_int, b: c_int, c: c_int, roles_mask: c_int);
    pub fn qt_set_clipboard(text: *const c_char);
    pub fn qt_run_app(argc: c_int, argv: *mut *mut c_char, qml_path: *const c_char) -> c_int;
}

pub const KIND_ARTICLES: i32 = 0;
pub const KIND_FEED_LABELS: i32 = 1;
pub const KIND_FEED: i32 = 2;

pub const UI_RESET_ARTICLES: i32 = 1;
pub const UI_RESET_LABELS: i32 = 2;
pub const UI_RESET_FEED_MODEL: i32 = 3;
pub const UI_DATA_CHANGED_ARTICLES: i32 = 4;
pub const UI_DATA_CHANGED_LABELS: i32 = 5;
pub const UI_DATA_CHANGED_FEEDS: i32 = 6;
pub const UI_TOTAL_UNREAD_CHANGED: i32 = 7;
pub const UI_REFRESH_FROM_DISK: i32 = 8;

pub const QT_USER_ROLE: i32 = 256;
pub const ROLE_ARTICLE_READ: i32 = QT_USER_ROLE + 1;
pub const ROLE_ARTICLE_STARRED: i32 = QT_USER_ROLE + 9;
pub const ROLE_FEED_UNREAD: i32 = QT_USER_ROLE + 3;
pub const ROLE_CATEGORY_UNREAD: i32 = QT_USER_ROLE + 5;

/// Converte roles Qt (`Qt.UserRole + n`) em bitmask para `qt_post_ui_event`.
pub fn roles_mask(roles: &[i32]) -> i32 {
    roles.iter().fold(0, |mask, role| mask | (1 << (role - QT_USER_ROLE)))
}

#[derive(Clone, Copy, Debug)]
pub struct UiEvent {
    pub kind: i32,
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub roles: i32,
}

impl UiEvent {
    pub fn new(kind: i32) -> Self {
        Self { kind, a: 0, b: 0, c: 0, roles: 0 }
    }
}

pub type Outbox = Vec<UiEvent>;

/// Publica todos os eventos após liberar o mutex de estado (evita reentrância Qt).
pub fn flush(outbox: Outbox) {
    for ev in outbox {
        post_event(ev.kind, ev.a, ev.b, ev.c, ev.roles);
    }
}

pub fn post_event(kind: i32, a: i32, b: i32, c: i32, roles: i32) {
    unsafe { qt_post_ui_event(kind, a, b, c, roles) }
}

pub fn set_clipboard(text: &str) {
    let text = into_c_string(text);
    unsafe {
        qt_set_clipboard(text);
        drop(CString::from_raw(text));
    }
}
