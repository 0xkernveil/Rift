mod covers;
mod library;

use library::Library;
use rift_engine::{Config, Event, Handle};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;

// AppKit calls into the library and input methods exclusively on its main thread.
// Session callbacks post to the main queue and never touch UI state directly.
thread_local! {
    static LIBRARY: RefCell<Option<Library>> = const {RefCell::new(None)};
    static SESSIONS: RefCell<HashMap<u64,Handle>> = RefCell::new(HashMap::new());
}

unsafe extern "C" {
    fn rift_run(error: *const c_char);
    fn rift_event(session: u64, kind: u8, text: *const c_char);
    fn rift_pixels(session: u64, width: u16, height: u16, bytes: *const u8, len: usize);
}

// Strings passed from AppKit are valid UTF-8 for the duration of a call.
unsafe fn string(ptr: *const c_char) -> String {
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rift_request(data: *const c_char) -> *mut c_char {
    let result = serde_json::from_str::<Value>(&unsafe { string(data) })
        .map_err(|_| "Invalid request.".to_string())
        .and_then(|req| {
            LIBRARY.with_borrow_mut(|lib| lib.as_mut().ok_or("Library unavailable.")?.command(req))
        });
    let value = result.unwrap_or_else(|e| json!({"error":e}));
    CString::new(value.to_string()).unwrap().into_raw()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rift_free(ptr: *mut c_char) {
    drop(unsafe { CString::from_raw(ptr) });
}

fn post(id: u64, kind: u8, text: &str) {
    let message = CString::new(text).unwrap_or_default();
    unsafe { rift_event(id, kind, message.as_ptr()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rift_start(
    session: u64,
    entry: u64,
    username: *const c_char,
    domain: *const c_char,
    password: *const c_char,
    pin: *const c_char,
    width: u16,
    height: u16,
) -> bool {
    let Some(saved) = LIBRARY.with_borrow(|lib| lib.as_ref()?.find(entry).cloned()) else {
        return false;
    };
    let profile = saved.profile;
    let config = Config {
        host: profile.host,
        port: profile.port,
        width,
        height,
        username: unsafe { string(username) },
        domain: unsafe { string(domain) },
        password: unsafe { string(password) },
        pin: saved.certificate.or_else(|| {
            if pin.is_null() {
                None
            } else {
                Some(unsafe { string(pin) })
            }
        }),
    };
    let Ok(handle) = rift_engine::start(config, move |event| match event {
        Event::Status(s) => post(session, 0, &s),
        Event::Certificate { sha256 } => post(session, 1, &sha256),
        Event::Error(e) => post(session, 2, &e),
        Event::Disconnected => post(session, 3, ""),
        Event::Frame {
            width,
            height,
            rgba,
        } => {
            // AppKit takes ownership. Its data provider releases this buffer
            // once the display layer stops referencing it.
            let bytes = Box::into_raw(rgba.into_boxed_slice());
            unsafe { rift_pixels(session, width, height, bytes.cast(), bytes.len()) };
        }
    }) else {
        return false;
    };
    SESSIONS.with_borrow_mut(|sessions| sessions.insert(session, handle));
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rift_release_pixels(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

#[unsafe(no_mangle)]
extern "C" fn rift_finished(session: u64) {
    SESSIONS.with_borrow_mut(|s| s.remove(&session));
}

fn input(session: u64, action: impl FnOnce(&Handle)) {
    SESSIONS.with_borrow(|s| {
        if let Some(h) = s.get(&session) {
            action(h)
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn rift_disconnect(session: u64) {
    input(session, Handle::disconnect)
}
#[unsafe(no_mangle)]
extern "C" fn rift_key(session: u64, key: u8, extended: bool, down: bool) {
    input(session, |h| h.key(key, extended, down))
}
#[unsafe(no_mangle)]
extern "C" fn rift_move(session: u64, x: u16, y: u16) {
    input(session, |h| h.mouse_move(x, y))
}
#[unsafe(no_mangle)]
extern "C" fn rift_button(session: u64, button: u8, down: bool, x: u16, y: u16) {
    input(session, |h| h.mouse_button(button, down, x, y))
}
#[unsafe(no_mangle)]
extern "C" fn rift_wheel(session: u64, delta: i16, x: u16, y: u16) {
    input(session, |h| h.wheel(delta, x, y))
}

fn main() {
    let home = PathBuf::from(std::env::var_os("HOME").expect("Missing home directory"));
    let support = home.join("Library/Application Support");
    let dir = std::env::var_os("RIFT_LIBRARY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| support.join("Rift"));
    let library = Library::open(&dir);
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--import-rdm")) {
        let result = library.and_then(|mut lib| {
            let source = support.join("com.devolutions.remotedesktopmanager/Connections.db");
            let report = lib.command(json!({"op":"preview","paths":[source]}))?;
            let count = report["profiles"].as_array().unwrap().len();
            if count != 0 {
                lib.command(json!({"op":"import"}))?;
            }
            println!(
                "Imported {count}, duplicates {}, skipped {}.",
                report["duplicates"], report["skipped"]
            );
            Ok(())
        });
        if let Err(e) = result {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let error = match library {
        Ok(lib) => {
            LIBRARY.set(Some(lib));
            CString::default()
        }
        Err(e) => CString::new(e).unwrap_or_default(),
    };
    unsafe { rift_run(error.as_ptr()) }
}
