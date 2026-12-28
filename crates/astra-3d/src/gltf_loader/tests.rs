use super::*;

const WHITE: ColorRgba = ColorRgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn parse_obj_triangle_and_auto_computes_normal() {
    let obj = r#"
        # Simple CCW triangle in XY plane
        v 0.0 0.0 0.0
        v 2.0 0.0 0.0
        v 0.0 3.0 0.0
        f 1 2 3
    "#;
    let mesh = parse_obj_mesh(obj, WHITE).expect("valid OBJ triangle");
    assert!(mesh.is_valid());
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices.len(), 3);
    for v in &mesh.vertices {
        assert!(approx_eq(v.normal.x, 0.0, 1e-5));
        assert!(approx_eq(v.normal.y, 0.0, 1e-5));
        assert!(approx_eq(v.normal.z, 1.0, 1e-5));
        assert_eq!(v.color, WHITE);
    }
}

#[test]
fn parse_obj_quad_fan_triangulation_and_explicit_normals() {
    let obj = r#"
        v -1.0 -1.0 0.0
        v  1.0 -1.0 0.0
        v  1.0  1.0 0.0
        v -1.0  1.0 0.0
        vn 0.0 0.0 -1.0
        f 1//1 2//1 3//1 4//1
    "#;
    let mesh = parse_obj_mesh(obj, WHITE).expect("valid OBJ quad");
    assert!(mesh.is_valid());
    assert_eq!(mesh.triangle_count(), 2);
    assert_eq!(mesh.vertices.len(), 6);
    for v in &mesh.vertices {
        assert!(approx_eq(v.normal.z, -1.0, 1e-5));
    }
}

#[test]
fn parse_obj_supports_negative_indices_and_rejects_invalid_input() {
    let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
    let mesh = parse_obj_mesh(obj, WHITE).expect("negative OBJ indices");
    assert_eq!(mesh.triangle_count(), 1);

    assert!(parse_obj_mesh("# empty", WHITE).is_err());
    assert!(parse_obj_mesh("v 0 0 0\nf 1 2 3", WHITE).is_err());
    assert!(parse_obj_mesh("v 0 0 0\nv 1 0 0\nf 1 2", WHITE).is_err());
}

#[test]
fn gpu_mesh_conversion_computes_bounds_and_preserves_geometry() {
    let cube = Mesh3D::cube(4.0, WHITE);
    let gpu = GpuMesh3D::from_mesh(&cube);
    assert!(gpu.is_valid());
    assert_eq!(gpu.vertices.len(), cube.vertices.len());
    assert_eq!(gpu.indices, cube.indices);
    assert_eq!(gpu.triangle_count(), 12);
    assert_eq!(gpu.bounds_min, [-2.0, -2.0, -2.0]);
    assert_eq!(gpu.bounds_max, [2.0, 2.0, 2.0]);
    assert_eq!(gpu.center(), [0.0, 0.0, 0.0]);
    assert_eq!(gpu.extents(), [4.0, 4.0, 4.0]);

    let empty = GpuMesh3D::from_mesh(&Mesh3D::default());
    assert_eq!(empty.vertices.len(), 0);
    assert_eq!(empty.bounds_min, [0.0, 0.0, 0.0]);
    assert_eq!(empty.bounds_max, [0.0, 0.0, 0.0]);
}

#[test]
fn parse_gltf_embedded_json_extracts_meshes_nodes_and_materials() {
    let gltf = r#"{
        "asset": { "version": "2.0" },
        "meshes": [
            { "name": "HeroCube", "primitives": [{ "mode": 4 }, { "mode": 4 }] }
        ],
        "nodes": [
            {
                "name": "RootNode",
                "mesh": 0,
                "translation": [1.0, 2.5, -3.0],
                "rotation": [0.0, 0.7071, 0.0, 0.7071],
                "scale": [2.0, 2.0, 2.0]
            },
            { "name": "DefaultNode" }
        ],
        "materials": [
            {
                "name": "BrushedSteel",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.8, 0.85, 0.9, 1.0],
                    "metallicFactor": 0.92,
                    "roughnessFactor": 0.28
                }
            }
        ]
    }"#;

    let info = parse_gltf_embedded_json(gltf).expect("valid glTF JSON");
    assert_eq!(info.asset_version.as_deref(), Some("2.0"));
    assert_eq!(info.meshes.len(), 1);
    assert_eq!(info.meshes[0].name, "HeroCube");
    assert_eq!(info.meshes[0].primitive_count, 2);

    assert_eq!(info.nodes.len(), 2);
    assert_eq!(info.nodes[0].name, "RootNode");
    assert_eq!(info.nodes[0].mesh, Some(0));
    assert_eq!(info.nodes[0].translation, [1.0, 2.5, -3.0]);
    assert_eq!(info.nodes[0].scale, [2.0, 2.0, 2.0]);
    assert_eq!(info.nodes[1].translation, [0.0, 0.0, 0.0]);
    assert_eq!(info.nodes[1].rotation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(info.nodes[1].scale, [1.0, 1.0, 1.0]);

    assert_eq!(info.materials.len(), 1);
    assert_eq!(info.materials[0].name, "BrushedSteel");
    assert_eq!(info.materials[0].base_color_factor, [0.8, 0.85, 0.9, 1.0]);
    assert!(approx_eq(info.materials[0].metallic_factor, 0.92, 1e-5));
    assert!(approx_eq(info.materials[0].roughness_factor, 0.28, 1e-5));

    assert!(parse_gltf_embedded_json("not valid json").is_err());
    assert!(parse_gltf_embedded_json("[1, 2, 3]").is_err());
}
