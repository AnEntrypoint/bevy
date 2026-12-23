use std::cell::RefCell;

use bevy_jayzee::shell::lobby::{Action, Lobby};
use bevy_jayzee::shell::seam::SeatKind;

thread_local! {
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    static LAST_ERROR: RefCell<String> = RefCell::new(String::new());
}

fn put_out(bytes: Vec<u8>) -> u32 {
    let len = bytes.len() as u32;
    OUT.with(|o| *o.borrow_mut() = bytes);
    len
}

fn fail(message: &str) {
    LAST_ERROR.with(|e| *e.borrow_mut() = message.to_owned());
}

#[no_mangle]
pub extern "C" fn lobby_new(server: u32) -> *mut Lobby {
    Box::into_raw(Box::new(if server != 0 { Lobby::server() } else { Lobby::joiner() }))
}

#[no_mangle]
pub extern "C" fn lobby_is_server(lobby: *mut Lobby) -> u32 {
    u32::from(unsafe { &*lobby }.is_server())
}

#[no_mangle]
pub extern "C" fn lobby_act(lobby: *mut Lobby, from: u32, kind: u32, arg: u32) -> i32 {
    let lobby = unsafe { &mut *lobby };
    let action = match kind {
        0 => Action::Claim(arg as u8),
        1 => Action::Mode(arg as u8),
        2 => Action::FillBots,
        3 => Action::Remove(arg as u8),
        4 => Action::Start,
        _ => return -2,
    };
    match lobby.act(from, action) {
        Ok(()) => 0,
        Err(message) => {
            fail(message);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn lobby_receive(lobby: *mut Lobby, from: u32, ptr: *const u8, len: u32) -> i32 {
    let lobby = unsafe { &mut *lobby };
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    match lobby.receive(from, bytes) {
        Ok(()) => 0,
        Err(message) => {
            fail(message);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn lobby_take_outbox(lobby: *mut Lobby) -> u32 {
    let lobby = unsafe { &mut *lobby };
    let mut out = Vec::new();
    for action in lobby.take_outbox() {
        let bytes = action.encode();
        out.push(bytes.len() as u8);
        out.extend_from_slice(&bytes);
    }
    put_out(out)
}

#[no_mangle]
pub extern "C" fn lobby_encode(lobby: *mut Lobby) -> u32 {
    put_out(unsafe { &*lobby }.encode())
}

#[no_mangle]
pub extern "C" fn lobby_adopt(lobby: *mut Lobby, ptr: *const u8, len: u32) -> i32 {
    let lobby = unsafe { &mut *lobby };
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    match lobby.adopt(bytes) {
        Ok(()) => 0,
        Err(message) => {
            fail(message);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn lobby_mark_ready(lobby: *mut Lobby) {
    unsafe { &mut *lobby }.mark_world_ready();
}

#[no_mangle]
pub extern "C" fn lobby_seat_kind(lobby: *mut Lobby, index: u32) -> u32 {
    match unsafe { &*lobby }.seats.get(index as usize).map(|s| s.kind) {
        Some(SeatKind::Human) => 1,
        Some(SeatKind::Bot) => 2,
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn lobby_seat_peer(lobby: *mut Lobby, index: u32) -> u32 {
    unsafe { &*lobby }.seats.get(index as usize).map(|s| s.peer).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn lobby_mode(lobby: *mut Lobby) -> u32 {
    u32::from(unsafe { &*lobby }.mode)
}

#[no_mangle]
pub extern "C" fn lobby_drafting(lobby: *mut Lobby) -> u32 {
    u32::from(unsafe { &*lobby }.drafting)
}

#[no_mangle]
pub extern "C" fn lobby_tick(lobby: *mut Lobby) {
    unsafe { &mut *lobby }.tick();
}

#[no_mangle]
pub extern "C" fn lobby_started(lobby: *mut Lobby) -> u32 {
    u32::from(unsafe { &*lobby }.started)
}

#[no_mangle]
pub extern "C" fn lobby_last_error() -> u32 {
    let text = LAST_ERROR.with(|e| e.borrow().clone()).into_bytes();
    put_out(text)
}

#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn alloc(len: u32) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len as usize);
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

#[no_mangle]
pub extern "C" fn dealloc(ptr: *mut u8, len: u32) {
    unsafe { drop(Vec::from_raw_parts(ptr, 0, len as usize)) };
}
