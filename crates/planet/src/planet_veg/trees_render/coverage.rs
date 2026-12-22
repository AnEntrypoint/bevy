use super::assets::{LayerStack, SpeciesMaterial};
use crate::planet_lod::yield_slice::yield_slice;

const SMALLEST_PX: u32 = 8;
const SAMPLES: usize = 128;
const SEARCH_STEPS: usize = 12;
const LARGEST_SCALE: f32 = 8.0;
const DEFAULT_CUTOFF: f32 = 0.5;

fn scaled(alpha: u8, scale: f32) -> u8 {
    (f32::from(alpha) * scale).round().min(255.0) as u8
}

fn coverage(mip: &[u8], side: usize, scale: f32, cutoff: f32) -> f32 {
    let taps: Vec<(usize, usize, f32)> = (0..SAMPLES)
        .map(|at| {
            let place = ((at as f32 + 0.5) / SAMPLES as f32 * side as f32 - 0.5).max(0.0);
            let low = place as usize;
            (low, (low + 1).min(side - 1), place - low as f32)
        })
        .collect();
    let alpha: Vec<f32> = mip.chunks_exact(4).map(|texel| f32::from(scaled(texel[3], scale)) / 255.0).collect();
    let covered = taps
        .iter()
        .flat_map(|down| taps.iter().map(move |across| (down, across)))
        .filter(|(down, across)| {
            let ((top, bottom, y), (left, right, x)) = (**down, **across);
            let row = |line: usize| alpha[line * side + left] * (1.0 - x) + alpha[line * side + right] * x;
            row(top) * (1.0 - y) + row(bottom) * y >= cutoff
        })
        .count();
    covered as f32 / (SAMPLES * SAMPLES) as f32
}

fn scale_for(mip: &[u8], side: usize, cutoff: f32, wanted: f32) -> f32 {
    let (mut low, mut high) = (0.0, LARGEST_SCALE);
    for _ in 0..SEARCH_STEPS {
        let middle = (low + high) * 0.5;
        if coverage(mip, side, middle, cutoff) < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

fn mip_sides(stack: &LayerStack) -> Vec<usize> {
    (0..stack.mips).map(|mip| (stack.size_px >> mip).max(1) as usize).collect()
}

pub async fn keep_leaf_coverage(stack: LayerStack, materials: &[SpeciesMaterial]) -> LayerStack {
    let sides = mip_sides(&stack);
    let kept = sides.iter().filter(|side| **side >= SMALLEST_PX as usize).count().max(1);
    let layer_bytes: usize = sides.iter().map(|side| side * side * 4).sum();
    let mut data = Vec::with_capacity(stack.data.len());
    for (layer, chain) in stack.data.chunks_exact(layer_bytes).enumerate() {
        let cutoff = materials.iter().find(|material| material.leaf_layer as usize == layer).map_or(DEFAULT_CUTOFF, |material| material.leaf_alpha_test);
        let mut rest = chain;
        let mut wanted = 0.0;
        for (mip, side) in sides[..kept].iter().enumerate() {
            yield_slice().await;
            let (texels, after) = rest.split_at(side * side * 4);
            rest = after;
            if mip == 0 {
                wanted = coverage(texels, *side, 1.0, cutoff);
                data.extend_from_slice(texels);
                continue;
            }
            let scale = scale_for(texels, *side, cutoff, wanted);
            data.extend(texels.chunks_exact(4).flat_map(|texel| [texel[0], texel[1], texel[2], scaled(texel[3], scale)]));
        }
    }
    LayerStack { mips: kept as u32, data, ..stack }
}

#[cfg(test)]
mod tests {
    use super::super::assets::{build_tree_assets, species_directory};
    use super::super::{TextureBudget, TreeLook};
    use super::*;

    fn shares(stack: &LayerStack, materials: &[SpeciesMaterial]) -> Vec<Vec<f32>> {
        let sides = mip_sides(stack);
        let layer_bytes: usize = sides.iter().map(|side| side * side * 4).sum();
        let of_layer = |(layer, chain): (usize, &[u8])| {
            let cutoff = materials.iter().find(|material| material.leaf_layer as usize == layer).unwrap().leaf_alpha_test;
            let mut at = 0;
            let share = |side: &usize| {
                let texels = &chain[at..at + side * side * 4];
                at += texels.len();
                coverage(texels, *side, 1.0, cutoff)
            };
            sides.iter().map(share).collect()
        };
        stack.data.chunks_exact(layer_bytes).enumerate().map(of_layer).collect()
    }

    #[test]
    fn a_far_tree_keeps_the_leaves_of_a_near_one() {
        let assets = build_tree_assets(&species_directory(), TextureBudget::default(), TreeLook::default()).unwrap();
        let bare = shares(&assets.leaf, &assets.materials);
        assert!(bare.iter().all(|layer| layer[0] > 0.1 && layer[6] < layer[0] * 0.1), "the plain chain no longer loses its leaves: {bare:?}");
        let kept = bevy::tasks::block_on(keep_leaf_coverage(assets.leaf.clone(), &assets.materials));
        assert_eq!((kept.size_px, kept.layers, kept.mips), (128, 4, 5));
        for layer in shares(&kept, &assets.materials) {
            assert!(layer.iter().all(|share| (share / layer[0] - 1.0).abs() < 0.08), "{layer:?}");
        }
    }
}
