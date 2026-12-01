use super::fixed;
use super::world::EngineWorld;

pub const BUCKET_CAP: usize = 8;

pub fn new_buckets(cells: usize) -> (Vec<u8>, Vec<u32>, Vec<Vec<u32>>) {
    (vec![0; cells], vec![0; cells * BUCKET_CAP], vec![Vec::new(); cells])
}

fn bucket_push(w: &mut EngineWorld, cell: usize, i: usize) {
    let cnt = w.bucket_n[cell] as usize;
    if cnt < BUCKET_CAP {
        w.bucket_idx[cell * BUCKET_CAP + cnt] = i as u32;
        w.bucket_n[cell] += 1;
    } else {
        if w.bucket_over[cell].is_empty() {
            w.bucket_over_cells.push(cell as u32);
        }
        w.bucket_over[cell].push(i as u32);
    }
}

pub fn bucket_add(w: &mut EngineWorld, i: usize) {
    let (gw, gh) = (w.grid.w as i32, w.grid.h as i32);
    let cx = fixed::to_int(w.pos_x[i]);
    let cy = fixed::to_int(w.pos_y[i]);
    if cx < 0 || cy < 0 || cx >= gw || cy >= gh {
        return;
    }
    let cell = (cy * gw + cx) as usize;
    bucket_push(w, cell, i);
}

pub fn bucket_members(w: &EngineWorld, cell: usize) -> impl Iterator<Item = usize> + '_ {
    let inline = w.bucket_n[cell] as usize;
    let base = cell * BUCKET_CAP;
    w.bucket_idx[base..base + inline]
        .iter()
        .chain(w.bucket_over[cell].iter())
        .map(|&j| j as usize)
}

pub fn rebucket(w: &mut EngineWorld) {
    w.bucket_n.fill(0);
    for cell in std::mem::take(&mut w.bucket_over_cells) {
        w.bucket_over[cell as usize].clear();
    }
    let (gw, gh) = (w.grid.w as i32, w.grid.h as i32);
    for i in 0..w.n {
        if w.alive[i] == 0 {
            continue;
        }
        let cx = fixed::to_int(w.pos_x[i]);
        let cy = fixed::to_int(w.pos_y[i]);
        if cx < 0 || cy < 0 || cx >= gw || cy >= gh {
            continue;
        }
        let cell = (cy * gw + cx) as usize;
        bucket_push(w, cell, i);
    }
}
