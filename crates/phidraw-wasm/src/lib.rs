use phidraw_core::PhiDrawEngine;

pub struct WasmSession {
    engine: PhiDrawEngine,
    last_response: Vec<u8>,
}

#[no_mangle]
pub extern "C" fn phidraw_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `cap` must originate from `phidraw_alloc(cap)`.
#[no_mangle]
pub unsafe extern "C" fn phidraw_dealloc(ptr: *mut u8, cap: usize) {
    if !ptr.is_null() && cap > 0 {
        drop(Vec::from_raw_parts(ptr, 0, cap));
    }
}

#[no_mangle]
pub extern "C" fn phidraw_session_new() -> *mut WasmSession {
    let session = Box::new(WasmSession {
        engine: PhiDrawEngine::new(),
        last_response: Vec::new(),
    });
    Box::into_raw(session)
}

/// # Safety
/// `session` must be a valid pointer returned by `phidraw_session_new`.
#[no_mangle]
pub unsafe extern "C" fn phidraw_session_free(session: *mut WasmSession) {
    if !session.is_null() {
        drop(Box::from_raw(session));
    }
}

/// Dispatches a UTF-8 JSON command to the PhiDraw engine and stores the UTF-8 JSON response.
/// Returns the byte length of the response; read the pointer via `phidraw_response_ptr(session)`.
///
/// # Safety
/// `session` must be valid, and `(req_ptr, req_len)` must point to valid UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn phidraw_dispatch(
    session: *mut WasmSession,
    req_ptr: *const u8,
    req_len: usize,
) -> usize {
    if session.is_null() {
        return 0;
    }
    let sess = &mut *session;
    let slice = if req_len == 0 || req_ptr.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(req_ptr, req_len)
    };
    let req_str = std::str::from_utf8(slice).unwrap_or(r#"{"cmd":"get_scene"}"#);
    let resp = sess.engine.dispatch_json(req_str);
    sess.last_response = resp.into_bytes();
    sess.last_response.len()
}

/// # Safety
/// `session` must be a valid pointer returned by `phidraw_session_new`.
#[no_mangle]
pub unsafe extern "C" fn phidraw_response_ptr(session: *const WasmSession) -> *const u8 {
    if session.is_null() {
        return std::ptr::null();
    }
    (*session).last_response.as_ptr()
}
