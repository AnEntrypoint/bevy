use std::cell::RefCell;

use wasm_bindgen::prelude::wasm_bindgen;

use super::Solver;

#[derive(Default)]
struct Page {
    room: Vec<f64>,
    solver: Solver,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page::default());
}

#[wasm_bindgen]
pub fn physics_room(numbers: u32) -> u32 {
    PAGE.with_borrow_mut(|page| {
        let numbers = numbers as usize;
        if page.room.len() < numbers {
            page.room.resize(numbers.next_power_of_two(), 0.0);
        }
        page.room.as_mut_ptr() as u32
    })
}

#[wasm_bindgen]
pub fn physics_solve() -> bool {
    PAGE.with_borrow_mut(|page| {
        let Page { room, solver } = page;
        solver.solve(room).is_ok()
    })
}
