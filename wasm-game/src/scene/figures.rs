use bevy::prelude::*;

const SEAT: f32 = 0.05;
pub const BUILDING_HEIGHT: f32 = 1.29;

fn joined(first: Mesh, rest: impl IntoIterator<Item = Mesh>) -> Mesh {
    rest.into_iter().fold(first, |mut whole, part| {
        whole.merge(&part).expect("bevy's own shapes share one vertex layout");
        whole
    })
}

fn raised(shape: impl Into<Mesh>, x: f32, y: f32, z: f32) -> Mesh {
    shape.into().translated_by(Vec3::new(x, y, z))
}

pub fn person() -> Mesh {
    let arm = |side: f32| {
        let leaning = Transform::from_xyz(side * 0.23, 0.46, 0.02).with_rotation(Quat::from_rotation_z(side * 0.22));
        Mesh::from(Capsule3d::new(0.05, 0.24)).transformed_by(leaning)
    };
    joined(
        raised(Cylinder::new(0.24, SEAT), 0.0, SEAT / 2.0, 0.0),
        [
            raised(ConicalFrustum { radius_top: 0.13, radius_bottom: 0.21, height: 0.55 }, 0.0, 0.32, 0.0),
            raised(Sphere::new(0.17), 0.0, 0.58, 0.0),
            raised(Sphere::new(0.125), 0.0, 0.85, 0.02),
            arm(-1.0),
            arm(1.0),
        ],
    )
}

pub fn building() -> Mesh {
    let merlons = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)].map(|(x, z): (f32, f32)| raised(Cuboid::new(0.16, 0.14, 0.16), x * 0.22, 1.22, z * 0.22));
    joined(
        raised(Cuboid::new(0.9, 0.12, 0.9), 0.0, 0.06, 0.0),
        [raised(ConicalFrustum { radius_top: 0.27, radius_bottom: 0.38, height: 0.9 }, 0.0, 0.57, 0.0), raised(Cylinder::new(0.36, 0.14), 0.0, 1.08, 0.0)].into_iter().chain(merlons),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn extent(mesh: &Mesh) -> (Vec3, Vec3) {
        let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("a figure has positions") };
        positions.iter().map(|at| Vec3::from(*at)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| (low.min(at), high.max(at)))
    }

    #[test]
    fn stand_ins_stand_on_the_ground_inside_the_width_of_their_model() {
        for (figure, tall) in [(person(), 0.9..1.05), (building(), 1.2..1.35)] {
            let (low, high) = extent(&figure);
            assert!(low.y.abs() < 1e-3, "feet at {}", low.y);
            assert!(tall.contains(&high.y), "{} high", high.y);
            assert!(low.x >= -0.5 && low.z >= -0.5 && high.x <= 0.5 && high.z <= 0.5, "{low} to {high}");
            assert_eq!(figure.attribute(Mesh::ATTRIBUTE_NORMAL).map(VertexAttributeValues::len), figure.attribute(Mesh::ATTRIBUTE_POSITION).map(VertexAttributeValues::len));
        }
    }
}
