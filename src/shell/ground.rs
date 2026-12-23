use std::sync::Arc;
use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::ground_look::{control_image, detail_image, packed_slope};
use super::match_view::MapTerrain;
use super::plugin::MatchTerrain;
use super::seam::{EngineHandle, Terrain};
use jayzee_engine::grid::Grid;
use jayzee_engine::ground_splat::{self, ControlMap, Layer, BLOCKED_BIT, CLIFF_BIT, LAYER_TINTS};
use jayzee_engine::heightfield::Heightfield;
use jayzee_engine::sliced::{pause, Work};

pub const GROUND_RES: usize = 2;
pub const GROUND_UV_PER_CELL: f64 = 0.25;
const FRAME_SHARE: Duration = Duration::from_millis(4);
const COLOUR_PATHS: [&str; 4] = ["rts/textures/grass.jpg", "rts/textures/grass_b_256.jpg", "rts/textures/lane_earth_256.jpg", "rts/textures/rock024_color.jpg"];
const DISP_PATHS: [&str; 4] = ["rts/textures/grass_disp.jpg", "rts/textures/grass_b_256_disp.jpg", "rts/textures/lane_disp.jpg", "rts/textures/rock024_disp.jpg"];

#[derive(Resource)]
pub struct GroundTextures {
    colour: [Handle<Image>; 4],
    disp: [Handle<Image>; 4],
}

impl GroundTextures {
    fn take(&self, images: &mut Assets<Image>) -> Option<Sources> {
        let handles = || self.colour.iter().chain(&self.disp);
        if !handles().all(|handle| images.get(handle).is_some_and(|image| image.data.is_some())) {
            return None;
        }
        let mut taken = handles().filter_map(|handle| images.remove(handle)).filter_map(Source::of);
        let mut four = || Some([taken.next()?, taken.next()?, taken.next()?, taken.next()?]);
        Some(Sources { colour: four()?, disp: four()? })
    }
}

struct Source {
    texels: Vec<u8>,
    width: usize,
    height: usize,
}

impl Source {
    fn of(image: Image) -> Option<Source> {
        let size = image.texture_descriptor.size;
        Some(Source { texels: image.data?, width: size.width as usize, height: size.height as usize })
    }

    fn layer(&self) -> Layer<'_> {
        (&self.texels, self.width, self.height)
    }
}

struct Sources {
    colour: [Source; 4],
    disp: [Source; 4],
}

struct Swatches {
    colour: [Vec<u8>; 4],
    disp: [Vec<u8>; 4],
    side: usize,
}

struct Detail {
    texels: Vec<u8>,
    side: usize,
    levels: u32,
    swatches: Swatches,
}

struct Cells {
    splat: ControlMap,
    slopes: Vec<f64>,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Field(Work<Heightfield>),
    Cells(Work<(Cells, Vec<u8>)>),
    Dress,
    Board(Work<Image>),
}

#[derive(Resource, Default)]
pub struct GroundPlan {
    pub field: Option<Arc<Heightfield>>,
    pub control: Option<Handle<Image>>,
    pub detail: Option<Handle<Image>>,
    pub board: Option<Handle<Image>>,
    grid: Arc<Grid>,
    cells: Option<Arc<Cells>>,
    mixing: Option<Work<Detail>>,
    swatches: Option<Arc<Swatches>>,
    stage: Stage,
}

#[derive(Resource)]
pub struct TerrainImage {
    pub handle: Handle<Image>,
    pub baked: bool,
}

pub fn load_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    let load = |path: &'static str| asset_server.load_builder().with_settings(|settings: &mut ImageLoaderSettings| settings.asset_usage = RenderAssetUsages::MAIN_WORLD).load(path);
    commands.insert_resource(GroundTextures { colour: COLOUR_PATHS.map(load), disp: DISP_PATHS.map(load) });
}

fn shapes_ground(flags: u8) -> u8 {
    flags & (BLOCKED_BIT | CLIFF_BIT)
}

impl GroundPlan {
    fn is_of(&self, terrain: &Terrain) -> bool {
        let grid = &self.grid;
        (grid.w, grid.h, grid.height_step) == (terrain.w, terrain.h, terrain.height_step)
            && grid.heights == terrain.heights
            && grid.tiles == terrain.tiles
            && grid.flags.iter().copied().map(shapes_ground).eq(terrain.flags.iter().copied().map(shapes_ground))
    }

    pub fn begin(&mut self, terrain: Terrain) {
        if self.is_of(&terrain) {
            return;
        }
        let Terrain { w, h, flags, heights, tiles, height_step, .. } = terrain;
        let grid = Arc::new(Grid { w, h, flags, heights, height_step, tiles });
        self.grid = grid.clone();
        (self.field, self.control, self.board, self.cells) = (None, None, None, None);
        self.stage = if w == 0 || h == 0 { Stage::Idle } else { Stage::Field(Work::new(async move { Heightfield::from_grid_sliced(&grid).await })) };
    }

    pub fn advance(&mut self, textures: Option<&GroundTextures>, images: &mut Assets<Image>) -> bool {
        match &mut self.stage {
            Stage::Idle => return false,
            Stage::Field(work) => {
                if let Some(field) = work.step() {
                    let field = Arc::new(field);
                    self.field = Some(field.clone());
                    self.stage = Stage::Cells(Work::new(cells_of(self.grid.clone(), field)));
                }
            }
            Stage::Cells(work) => {
                if let Some((cells, texels)) = work.step() {
                    self.control = Some(images.add(control_image(cells.splat.w, cells.splat.h, texels)));
                    self.cells = Some(Arc::new(cells));
                    self.stage = Stage::Dress;
                }
            }
            Stage::Dress => return self.dress(textures, images),
            Stage::Board(work) => {
                if let Some(board) = work.step() {
                    self.board = Some(images.add(board));
                    self.cells = None;
                    self.stage = Stage::Idle;
                }
            }
        }
        true
    }

    fn dress(&mut self, textures: Option<&GroundTextures>, images: &mut Assets<Image>) -> bool {
        if let (Some(cells), Some(swatches)) = (&self.cells, &self.swatches) {
            self.stage = Stage::Board(Work::new(board_of(cells.clone(), swatches.clone())));
            return true;
        }
        if let Some(work) = &mut self.mixing {
            if let Some(detail) = work.step() {
                self.detail = Some(images.add(detail_image(detail.side, detail.levels, detail.texels)));
                self.swatches = Some(Arc::new(detail.swatches));
                self.mixing = None;
            }
            return true;
        }
        self.mixing = textures.and_then(|textures| textures.take(images)).map(|sources| Work::new(detail_of(sources)));
        self.mixing.is_some()
    }
}

async fn cells_of(grid: Arc<Grid>, field: Arc<Heightfield>) -> (Cells, Vec<u8>) {
    let splat = ground_splat::control_map_sliced(&grid).await;
    let mut slopes = Vec::with_capacity(grid.w * grid.h);
    for y in 0..grid.h {
        if y % 16 == 0 {
            pause().await;
        }
        slopes.extend((0..grid.w).map(|x| slope_at(&field, x, y)));
    }
    let mut texels = Vec::with_capacity(slopes.len() * 8);
    for share in &splat.data {
        texels.extend_from_slice(share);
    }
    pause().await;
    for (variant, slope) in splat.variant.iter().zip(&slopes) {
        let [high, low] = packed_slope(*slope);
        texels.extend_from_slice(&[*variant, high, low, 255]);
    }
    (Cells { splat, slopes }, texels)
}

async fn detail_of(sources: Sources) -> Detail {
    let side = sources.colour.iter().chain(&sources.disp).map(|source| source.width.max(source.height)).max().unwrap_or(1);
    let levels = side.ilog2() + 1;
    let level = (side as f64 * GROUND_UV_PER_CELL / GROUND_RES as f64).log2().round().clamp(0.0, f64::from(levels - 1)) as u32;
    let swatch = |chain: &[u8]| ground_splat::chain_level(chain, side, level).0.to_vec();
    let mut texels = Vec::new();
    let mut swatches = Swatches { colour: Default::default(), disp: Default::default(), side: (side >> level).max(1) };
    for layer in 0..4 {
        let mut colour = ground_splat::layer_chain_sliced(sources.colour[layer].layer(), side).await;
        let disp = ground_splat::layer_chain_sliced(sources.disp[layer].layer(), side).await;
        swatches.colour[layer] = swatch(&colour);
        swatches.disp[layer] = swatch(&disp);
        for (mixed, raised) in colour.chunks_exact_mut(4).zip(disp.chunks_exact(4)) {
            mixed[3] = raised[0];
        }
        texels.append(&mut colour);
        pause().await;
    }
    Detail { texels, side, levels, swatches }
}

async fn board_of(cells: Arc<Cells>, swatches: Arc<Swatches>) -> Image {
    let splat = &cells.splat;
    let side = swatches.side;
    let colour: [Layer; 4] = std::array::from_fn(|layer| (swatches.colour[layer].as_slice(), side, side));
    let disp: [Layer; 4] = std::array::from_fn(|layer| (swatches.disp[layer].as_slice(), side, side));
    let mut rgba = ground_splat::bake_sliced(splat, colour, Some(disp), LAYER_TINTS, GROUND_RES, GROUND_UV_PER_CELL, (splat.w as f64, splat.h as f64)).await;
    let (width, height) = (splat.w * GROUND_RES, splat.h * GROUND_RES);
    for (y, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
        if y % 16 == 0 {
            pause().await;
        }
        shade_row(row, GROUND_RES, &cells.slopes[y / GROUND_RES * splat.w..][..splat.w]);
    }
    let (mipped, levels) = ground_splat::mip_chain_sliced(&rgba, width, height).await;
    let size = Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(mipped);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mipmap_filter: ImageFilterMode::Linear, ..ImageSamplerDescriptor::linear() });
    image
}

pub fn plan_early(engine: Option<Res<EngineHandle>>, mut plan: ResMut<GroundPlan>) {
    if let Some(engine) = engine {
        plan.begin(engine.0.terrain());
    }
}

pub fn plan_for_match(terrain: Res<MatchTerrain>, mut plan: ResMut<GroundPlan>) {
    plan.begin(terrain.0.clone());
}

pub fn work_on_ground(textures: Option<Res<GroundTextures>>, mut plan: ResMut<GroundPlan>, mut images: ResMut<Assets<Image>>) {
    if matches!(plan.stage, Stage::Idle) {
        return;
    }
    let until = Instant::now() + FRAME_SHARE;
    while plan.advance(textures.as_deref(), &mut images) && Instant::now() < until {}
}

pub fn show_board(plan: Res<GroundPlan>, mut terrain: ResMut<TerrainImage>, mut boards: Query<&mut ImageNode, With<MapTerrain>>) {
    if terrain.baked {
        return;
    }
    let Some(board) = &plan.board else { return };
    for mut node in &mut boards {
        node.image = board.clone();
    }
    terrain.handle = board.clone();
    terrain.baked = true;
}

fn shade_row(row: &mut [u8], res: usize, slopes: &[f64]) {
    for (cell, slope) in row.chunks_exact_mut(res * 4).zip(slopes) {
        for texel in cell.chunks_exact_mut(4) {
            for channel in &mut texel[..3] {
                *channel = (f64::from(*channel) * slope).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn slope_at(field: &Heightfield, x: usize, y: usize) -> f64 {
    ground_splat::slope_factor(ground_splat::sun_diffuse(cell_normal(field, x, y)))
}

fn cell_normal(field: &Heightfield, x: usize, y: usize) -> [f64; 3] {
    let east = f64::from(field.corner(x + 1, y) + field.corner(x + 1, y + 1));
    let west = f64::from(field.corner(x, y) + field.corner(x, y + 1));
    let south = f64::from(field.corner(x, y + 1) + field.corner(x + 1, y + 1));
    let north = f64::from(field.corner(x, y) + field.corner(x + 1, y));
    let (dx, dz) = ((east - west) / 2.0, (south - north) / 2.0);
    let n = [-dx, 1.0, -dz];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    [n[0] / length, n[1] / length, n[2] / length]
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS_MAX: usize = 100_000;

    #[test]
    fn a_flat_field_leaves_the_texels_unchanged() {
        let flat = Heightfield { w: 2, h: 2, corners: vec![0.0; 9] };
        let slopes = [slope_at(&flat, 0, 0), slope_at(&flat, 1, 0)];
        let mut row = [100, 150, 200, 255].repeat(2 * 4);
        shade_row(&mut row, 4, &slopes);
        assert!(row.chunks_exact(4).all(|t| t == [100, 150, 200, 255]), "flat ground keeps its colour");
    }

    #[test]
    fn a_slope_facing_the_sun_is_brighter_and_keeps_alpha() {
        let slope = Heightfield { w: 1, h: 1, corners: vec![0.0, -0.5, 0.0, -0.5] };
        let mut row = [100, 100, 100, 255].repeat(2);
        shade_row(&mut row, 2, &[slope_at(&slope, 0, 0)]);
        assert!(row.chunks_exact(4).all(|t| t[0] > 100 && t[3] == 255), "sun side lifted: {row:?}");
    }

    fn terrain() -> Terrain {
        let (w, h) = (24, 20);
        let tiles = (0..w * h).map(|cell| if cell % w < 12 { 0 } else { 2 }).collect();
        Terrain { w, h, flags: vec![0; w * h], heights: vec![0; w * h], tiles, height_step: 1000, ..Default::default() }
    }

    fn plain(side: u32, texel: [u8; 4]) -> Image {
        Image::new(Extent3d { width: side, height: side, depth_or_array_layers: 1 }, TextureDimension::D2, texel.repeat((side * side) as usize), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::MAIN_WORLD)
    }

    fn textures(images: &mut Assets<Image>) -> GroundTextures {
        let colour = [plain(64, [40, 160, 40, 255]), plain(32, [90, 90, 90, 255]), plain(32, [160, 80, 40, 255]), plain(64, [120, 120, 120, 255])].map(|image| images.add(image));
        let disp = [64, 32, 64, 64].map(|side| images.add(plain(side, [128, 128, 128, 255])));
        GroundTextures { colour, disp }
    }

    fn finish(plan: &mut GroundPlan, textures: Option<&GroundTextures>, images: &mut Assets<Image>) {
        let steps = (0..STEPS_MAX).take_while(|_| plan.advance(textures, images)).count();
        assert!(steps < STEPS_MAX, "the ground is never finished");
    }

    #[test]
    fn the_board_is_painted_small_with_grass_and_lane_where_the_map_has_them() {
        let mut images = Assets::<Image>::default();
        let textures = textures(&mut images);
        let mut plan = GroundPlan::default();
        plan.begin(terrain());
        finish(&mut plan, None, &mut images);
        assert!(plan.field.is_some() && plan.control.is_some() && plan.board.is_none(), "the shape of the ground does not wait for its textures");
        finish(&mut plan, Some(&textures), &mut images);
        let board = images.get(plan.board.as_ref().expect("a painted board")).expect("the board image");
        let size = board.texture_descriptor.size;
        assert_eq!((size.width as usize, size.height as usize), (24 * GROUND_RES, 20 * GROUND_RES));
        let texels = board.data.as_ref().expect("texels");
        let at = |x: usize, y: usize| &texels[(y * GROUND_RES * 24 * GROUND_RES + x * GROUND_RES) * 4..][..3];
        let (grass, lane) = (at(1, 10), at(22, 10));
        assert!(grass[1] > grass[0] && grass[1] > grass[2], "the grass side is green: {grass:?}");
        assert!(lane[0] > lane[1] && lane[1] > lane[2], "the lane side is brown: {lane:?}");
        let detail = images.get(plan.detail.as_ref().expect("the mixed textures")).expect("the texture array");
        let (size, levels) = (detail.texture_descriptor.size, detail.texture_descriptor.mip_level_count);
        assert_eq!((size.width, size.depth_or_array_layers, levels), (64, 4, 7));
        assert_eq!(detail.data.as_ref().map(Vec::len), Some(4 * 4 * (0..7).map(|level| (64usize >> level).pow(2)).sum::<usize>()));
        assert!(textures.colour.iter().chain(&textures.disp).all(|handle| images.get(handle).is_none()), "the loaded pictures are let go");
    }

    #[test]
    fn a_plan_is_kept_for_the_same_ground_and_made_again_for_another() {
        let mut images = Assets::<Image>::default();
        let textures = textures(&mut images);
        let mut plan = GroundPlan::default();
        plan.begin(terrain());
        finish(&mut plan, Some(&textures), &mut images);
        let (board, detail) = (plan.board.clone(), plan.detail.clone());
        let mut felled = terrain();
        felled.flags[5] |= jayzee_engine::grid::TREE;
        plan.begin(felled);
        assert_eq!(plan.board, board, "a tree does not change the ground");
        let mut raised = terrain();
        raised.heights[30] = 1;
        plan.begin(raised);
        assert!(plan.board.is_none() && plan.field.is_none());
        finish(&mut plan, None, &mut images);
        assert!(plan.board.is_some() && plan.board != board && plan.detail == detail, "the textures are mixed once");
    }
}
