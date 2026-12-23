use super::cut::Look;
use crate::planet_veg::gpu::bands::{SHORE_BANDS, ShoreBand};
use crate::planet_veg::gpu::buffers::VegKind;
use crate::planet_veg::shore::{CONTACT_SHADE, DRIFTWOOD, FIRST_CLASS, PALM, SHORE_KEY, TUSSOCK};
use bevy::math::{DAffine3, DMat3, DQuat, DVec3, Quat, Vec3, Vec4};
use jayzee_world::place::BodyKey;

const TREE_TAG: u64 = 1;
const ROCK_TAG: u64 = 2;
const CHUNK_MASK: u64 = 0xff_ffff_ffff;
const KIND_AT: usize = 24 + 16;
const RECORDS_AT: usize = KIND_AT + 1 + 4;
const ROCK_CLASS_AT: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seat {
    pub kind: VegKind,
    pub chunk: u64,
    pub index: u32,
}

impl Seat {
    pub fn of(body: BodyKey) -> Option<Seat> {
        let kind = match body.0 >> 56 {
            TREE_TAG => VegKind::Tree,
            ROCK_TAG => VegKind::Rock,
            _ => return None,
        };
        Some(Seat { kind, chunk: body.0 >> 16 & CHUNK_MASK, index: (body.0 & 0xffff) as u32 })
    }
}

pub fn breaks(shore_class: u32) -> bool {
    matches!(shore_class, PALM..TUSSOCK | DRIFTWOOD)
}

pub fn shade_beside(placed: &[u8], seat: Seat) -> Option<Seat> {
    if seat.kind != VegKind::Rock || seat.chunk & SHORE_KEY == 0 {
        return None;
    }
    let word = |at: usize| Some(u32::from_le_bytes(placed.get(at..at + 4)?.try_into().ok()?));
    let count = word(KIND_AT + 1)? / seat.kind.record_bytes() as u32;
    let class = |index: u32| word(RECORDS_AT + index as usize * seat.kind.record_bytes() + ROCK_CLASS_AT)?.checked_sub(FIRST_CLASS);
    let casts = |index: u32| class(index).is_some_and(breaks);
    if !casts(seat.index) {
        return None;
    }
    let first = (0..count).find(|index| class(*index) == Some(CONTACT_SHADE))?;
    let index = first + (0..seat.index).filter(|index| casts(*index)).count() as u32;
    (index < count).then_some(Seat { index, ..seat })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planted {
    pub kind: VegKind,
    pub anchor: DVec3,
    pub rotation: Quat,
    pub local: Vec3,
    pub scale: f32,
    pub turn: Quat,
    pub yaw: f32,
    pub phase: f32,
    pub tint: u32,
    pub class: u32,
    pub squash: f32,
    pub variant: f32,
}

impl Planted {
    pub fn read(placed: &[u8], centre: DVec3, seat: Seat) -> Option<Planted> {
        let long = |at: usize| Some(f64::from_le_bytes(placed.get(at..at + 8)?.try_into().ok()?));
        let word = |at: usize| Some(u32::from_le_bytes(placed.get(at..at + 4)?.try_into().ok()?));
        let real = |at: usize| word(at).map(f32::from_bits);
        let turn = |at: usize| Some(Quat::from_xyzw(real(at)?, real(at + 4)?, real(at + 8)?, real(at + 12)?));
        let stride = seat.kind.record_bytes();
        let at = RECORDS_AT + seat.index as usize * stride;
        if usize::from(*placed.get(KIND_AT)?) != seat.kind.index() || at + stride > RECORDS_AT + word(KIND_AT + 1)? as usize {
            return None;
        }
        let common = Planted {
            kind: seat.kind,
            anchor: centre + DVec3::new(long(0)?, long(8)?, long(16)?),
            rotation: turn(24)?,
            local: Vec3::new(real(at)?, real(at + 4)?, real(at + 8)?),
            scale: real(at + 12)?,
            turn: turn(at + 16)?,
            yaw: 0.0,
            phase: 0.0,
            tint: 0,
            class: 0,
            squash: 1.0,
            variant: 0.0,
        };
        Some(match seat.kind {
            VegKind::Tree => Planted { yaw: real(at + 32)?, phase: real(at + 36)?, tint: word(at + 40)?, class: word(at + 48)? & 0xffff, ..common },
            _ => Planted { squash: real(at + 32)?, variant: real(at + 36)?, class: word(at + ROCK_CLASS_AT)?, ..common },
        })
    }

    pub fn geometry(&self, tree_species: u32) -> u32 {
        match self.kind {
            VegKind::Tree => (self.class >> 8) * tree_species + (self.class & 0xff),
            _ => self.class,
        }
    }

    pub fn shore_class(&self) -> Option<u32> {
        if self.kind == VegKind::Rock { self.class.checked_sub(FIRST_CLASS) } else { None }
    }

    pub fn is_woody(&self) -> bool {
        self.look() != Look::Rock
    }

    pub fn band(&self) -> Option<&'static ShoreBand> {
        SHORE_BANDS.get(self.shore_class()? as usize)
    }

    pub fn look(&self) -> Look {
        match (self.kind, self.shore_class()) {
            (VegKind::Tree, _) => Look::Tree,
            (_, Some(class)) => Look::Shore(class),
            _ => Look::Rock,
        }
    }

    pub fn root(&self) -> DVec3 {
        self.anchor + self.rotation.as_dquat() * self.local.as_dvec3()
    }

    pub fn world_from_mould(&self) -> DAffine3 {
        let turn = self.rotation.as_dquat() * self.turn.as_dquat() * DQuat::from_rotation_y(f64::from(self.yaw));
        let scale = f64::from(self.scale);
        let size = DVec3::new(scale, scale * f64::from(self.squash), scale);
        DAffine3 { matrix3: DMat3::from_quat(turn.normalize()) * DMat3::from_diagonal(size), translation: self.root() }
    }
}

pub fn rows(of: &DAffine3) -> [Vec4; 3] {
    let turned = of.matrix3.transpose();
    [0, 1, 2].map(|k| turned.col(k).extend(of.translation[k]).as_vec4())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_key_names_its_chunk_and_record() {
        let body = BodyKey(2 << 56 | 0x12_3456_789a << 16 | 77);
        assert_eq!(Seat::of(body), Some(Seat { kind: VegKind::Rock, chunk: 0x12_3456_789a, index: 77 }));
        assert_eq!(Seat::of(BodyKey(9 << 56)), None);
    }

    #[test]
    fn a_felled_shore_plant_takes_its_own_shade_with_it() {
        let classes = [PALM + 1, TUSSOCK, DRIFTWOOD, TUSSOCK - 1, CONTACT_SHADE, CONTACT_SHADE, CONTACT_SHADE];
        let mut placed = vec![0u8; KIND_AT];
        placed.push(VegKind::Rock.index() as u8);
        placed.extend_from_slice(&(classes.len() as u32 * 48).to_le_bytes());
        for class in classes {
            placed.extend_from_slice(&[0; ROCK_CLASS_AT]);
            placed.extend_from_slice(&(FIRST_CLASS + class).to_le_bytes());
            placed.extend_from_slice(&[0; 4]);
        }
        let seat = |index: u32| Seat { kind: VegKind::Rock, chunk: SHORE_KEY | 9, index };
        let shades = (0..classes.len() as u32).map(|index| shade_beside(&placed, seat(index)).map(|shade| shade.index)).collect::<Vec<_>>();
        assert_eq!(shades, [Some(4), None, Some(5), Some(6), None, None, None]);
        assert_eq!(shade_beside(&placed, Seat { chunk: 9, ..seat(0) }), None, "an inland rock has no shade record");
    }

    #[test]
    fn a_rock_record_is_read_back_and_its_squash_flattens_only_its_height() {
        let mut placed = Vec::new();
        [10.0f64, 20.0, 30.0].iter().for_each(|v| placed.extend_from_slice(&v.to_le_bytes()));
        [0.0f32, 0.0, 0.0, 1.0].iter().for_each(|v| placed.extend_from_slice(&v.to_le_bytes()));
        placed.push(VegKind::Rock.index() as u8);
        placed.extend_from_slice(&96u32.to_le_bytes());
        for scale in [1.0f32, 2.0] {
            [1.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 1.0, 0.5, 0.25].iter().for_each(|v: &f32| placed.extend_from_slice(&v.to_le_bytes()));
            placed.extend_from_slice(&3u32.to_le_bytes());
            placed.extend_from_slice(&0u32.to_le_bytes());
        }
        let seat = Seat { kind: VegKind::Rock, chunk: 0, index: 1 };
        let rock = Planted::read(&placed, DVec3::X, seat).unwrap();
        assert_eq!((rock.scale, rock.squash, rock.variant, rock.class), (2.0, 0.5, 0.25, 3));
        let top = rock.world_from_mould().transform_point3(DVec3::ONE);
        assert!((top - DVec3::new(14.0, 21.0, 32.0)).length() < 1e-9, "{top:?}");
        assert_eq!(Planted::read(&placed, DVec3::X, Seat { index: 2, ..seat }), None);
        assert_eq!(Planted::read(&placed, DVec3::X, Seat { kind: VegKind::Tree, index: 0, ..seat }), None);
    }
}
