//! wasm32 専用。入力・応答とも alloc/free と同じ長さで管理する。
const LIMIT: usize = 16 * 1024 * 1024;
#[no_mangle]
pub extern "C" fn ubnfc_editor_alloc(length: usize) -> *mut u8 {
    if length == 0 || length > LIMIT {
        return std::ptr::null_mut();
    }
    Box::into_raw(vec![0u8; length].into_boxed_slice()) as *mut u8
}
/// # Safety
/// ptr は alloc または request が返した未解放領域、length はその正確な長さ。
#[no_mangle]
pub unsafe extern "C" fn ubnfc_editor_free(ptr: *mut u8, length: usize) {
    if ptr.is_null() || length == 0 {
        return;
    }
    unsafe {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            ptr, length,
        )));
    }
}
/// # Safety
/// ptr/length は alloc で確保した読み取り可能な入力。所有権は呼び手に残る。
/// 応答は下位32bitがポインター、上位32bitが長さ。呼び手が free する。
#[no_mangle]
pub unsafe extern "C" fn ubnfc_editor_request(ptr: *const u8, length: usize) -> u64 {
    let response = if ptr.is_null() || length == 0 || length > LIMIT {
        "{\"error\":\"入力の長さが不正です\"}".to_owned()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, length) };
        match std::str::from_utf8(bytes) {
            Ok(text) => super::editor::request(text),
            Err(_) => "{\"error\":\"UTF-8 が不正です\"}".to_owned(),
        }
    };
    let bytes = response.into_bytes().into_boxed_slice();
    let length = bytes.len();
    let ptr = Box::into_raw(bytes) as *mut u8;
    ((length as u64) << 32) | (ptr as u32 as u64)
}
