//! Turn the tessellated flat panel into 3D triangles: split large triangles so perspective
//! does not bend the plate texture, lift the shapes painted on a cap, project everything.

use super::camera::Projector;
use super::scene::{FlatTri, PlateMap, Raised};
use egui::epaint::{ClippedPrimitive, Mesh, Primitive, TextureId, Vertex, WHITE_UV};
use egui::{Color32, Pos2};

/// Longest triangle edge, in world units, before it is split in four.
/// ASSUMED: 12 units (~1/80 of the plate width) keeps the affine texture error under a pixel on a
/// 1920 px wide view at the default camera, checked by eye on screenshots.
const MAX_EDGE: f32 = 12.0;
/// Recursion guard for [`subdivide`].
const MAX_DEPTH: u32 = 9;
/// egui meshes are split before this many vertices so indices stay small.
const MAX_VERTS: usize = 60_000;

/// One textured triangle in world `(x, y)` (its height is chosen when it is projected).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WTri {
    pub tex: TextureId,
    pub p: [[f32; 2]; 3],
    pub uv: [Pos2; 3],
    pub col: [Color32; 3],
}

/// Triangles that stay on the plate, and those that rise with each raised part.
#[derive(Debug, Default)]
pub struct Split {
    pub base: Vec<WTri>,
    pub parts: Vec<Vec<WTri>>,
}

/// Bucket grid over the raised parts' lift squares, for a fast "which cap is this on".
pub struct Grid {
    cell: f32,
    x0: f32,
    y0: f32,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<usize>>,
}

impl Grid {
    pub fn new(parts: &[Raised], half_w: f32, half_h: f32) -> Self {
        let cell = 16.0;
        let (x0, y0) = (-half_w, -half_h);
        let nx = ((2.0 * half_w) / cell).ceil().max(1.0) as usize;
        let ny = ((2.0 * half_h) / cell).ceil().max(1.0) as usize;
        let mut cells = vec![Vec::new(); nx * ny];
        let clampx = |v: f32| ((v - x0) / cell).floor().clamp(0.0, (nx - 1) as f32) as usize;
        let clampy = |v: f32| ((v - y0) / cell).floor().clamp(0.0, (ny - 1) as f32) as usize;
        for (i, p) in parts.iter().enumerate() {
            for gy in clampy(p.c[1] - p.lift[1])..=clampy(p.c[1] + p.lift[1]) {
                for gx in clampx(p.c[0] - p.lift[0])..=clampx(p.c[0] + p.lift[0]) {
                    cells[gy * nx + gx].push(i);
                }
            }
        }
        Self {
            cell,
            x0,
            y0,
            nx,
            ny,
            cells,
        }
    }

    /// Nearest part whose lift square holds `p`.
    pub fn part_at(&self, parts: &[Raised], p: [f32; 2]) -> Option<usize> {
        let gx = ((p[0] - self.x0) / self.cell).floor();
        let gy = ((p[1] - self.y0) / self.cell).floor();
        if gx < 0.0 || gy < 0.0 || gx >= self.nx as f32 || gy >= self.ny as f32 {
            return None;
        }
        let d2 = |i: usize| {
            let c = parts[i].c;
            (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)
        };
        self.cells[gy as usize * self.nx + gx as usize]
            .iter()
            .copied()
            .filter(|&i| parts[i].lifts(p))
            .min_by(|&a, &b| d2(a).total_cmp(&d2(b)))
    }
}

fn mid_c(a: Color32, b: Color32) -> Color32 {
    let m = |x: u8, y: u8| ((x as u16 + y as u16) / 2) as u8;
    Color32::from_rgba_premultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

/// Split `t` into four until every edge is at most [`MAX_EDGE`].
pub fn subdivide(t: WTri, depth: u32, out: &mut Vec<WTri>) {
    let e = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let longest = e(t.p[0], t.p[1])
        .max(e(t.p[1], t.p[2]))
        .max(e(t.p[2], t.p[0]));
    if longest <= MAX_EDGE || depth >= MAX_DEPTH {
        out.push(t);
        return;
    }
    let mid = |i: usize, j: usize| {
        (
            [(t.p[i][0] + t.p[j][0]) * 0.5, (t.p[i][1] + t.p[j][1]) * 0.5],
            Pos2::new((t.uv[i].x + t.uv[j].x) * 0.5, (t.uv[i].y + t.uv[j].y) * 0.5),
            mid_c(t.col[i], t.col[j]),
        )
    };
    let (m01, m12, m20) = (mid(0, 1), mid(1, 2), mid(2, 0));
    let v = |i: usize| (t.p[i], t.uv[i], t.col[i]);
    let mk = |a: ([f32; 2], Pos2, Color32),
              b: ([f32; 2], Pos2, Color32),
              c: ([f32; 2], Pos2, Color32)| WTri {
        tex: t.tex,
        p: [a.0, b.0, c.0],
        uv: [a.1, b.1, c.1],
        col: [a.2, b.2, c.2],
    };
    for s in [
        mk(v(0), m01, m20),
        mk(m01, v(1), m12),
        mk(m20, m12, v(2)),
        mk(m01, m12, m20),
    ] {
        subdivide(s, depth + 1, out);
    }
}

/// Sort the tessellated flat panel into plate and raised triangles (world space, split).
/// Shapes drawn with a plate texture never rise: the plate itself stays flat under the caps.
pub fn split(
    prims: Vec<ClippedPrimitive>,
    map: &PlateMap,
    plate_tex: &[TextureId],
    parts: &[Raised],
    grid: &Grid,
) -> Split {
    let mut out = Split {
        base: Vec::new(),
        parts: vec![Vec::new(); parts.len()],
    };
    for cp in prims {
        let Primitive::Mesh(mesh) = cp.primitive else {
            continue;
        };
        let is_plate = plate_tex.contains(&mesh.texture_id);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let vs = [0, 1, 2].map(|k| mesh.vertices[tri[k] as usize]);
            let centroid = Pos2::new(
                (vs[0].pos.x + vs[1].pos.x + vs[2].pos.x) / 3.0,
                (vs[0].pos.y + vs[1].pos.y + vs[2].pos.y) / 3.0,
            );
            if !cp.clip_rect.contains(centroid) {
                continue;
            }
            let t = WTri {
                tex: mesh.texture_id,
                p: vs.map(|v| map.to_world(v.pos)),
                uv: vs.map(|v| v.uv),
                col: vs.map(|v| v.color),
            };
            let dst = if is_plate {
                &mut out.base
            } else {
                match grid.part_at(parts, map.to_world(centroid)) {
                    Some(i) => &mut out.parts[i],
                    None => &mut out.base,
                }
            };
            subdivide(t, 0, dst);
        }
    }
    out
}

/// Growing list of egui meshes, one per texture run.
#[derive(Default)]
pub struct MeshOut {
    pub meshes: Vec<Mesh>,
}

impl MeshOut {
    fn push(&mut self, tex: TextureId, v: [Vertex; 3]) {
        let need_new = match self.meshes.last() {
            Some(m) => m.texture_id != tex || m.vertices.len() + 3 > MAX_VERTS,
            None => true,
        };
        if need_new {
            self.meshes.push(Mesh::with_texture(tex));
        }
        let m = self.meshes.last_mut().expect("pushed above");
        let base = m.vertices.len() as u32;
        m.vertices.extend_from_slice(&v);
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// Project textured triangles raised to height `z`.
    pub fn textured(&mut self, tris: &[WTri], z: f32, pr: &Projector) {
        for t in tris {
            let mut v = [Vertex::default(); 3];
            let mut ok = true;
            for (k, out) in v.iter_mut().enumerate() {
                match pr.project([t.p[k][0], t.p[k][1], z]) {
                    Some((pos, _)) => {
                        *out = Vertex {
                            pos,
                            uv: t.uv[k],
                            color: t.col[k],
                        }
                    }
                    None => ok = false,
                }
            }
            if ok {
                self.push(t.tex, v);
            }
        }
    }

    /// Project lit untextured triangles (walls, body, shadow).
    pub fn flat(&mut self, tris: &[FlatTri], pr: &Projector) {
        for (p, c) in tris {
            let v = p.map(|w| pr.project(w));
            if let [Some(a), Some(b), Some(d)] = v {
                let vx = |pos: Pos2| Vertex {
                    pos,
                    uv: WHITE_UV,
                    color: *c,
                };
                self.push(TextureId::default(), [vx(a.0), vx(b.0), vx(d.0)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::camera::Camera;
    use super::super::scene::Footprint;
    use super::*;
    use egui::{pos2, vec2, Rect};

    fn tri(size: f32) -> WTri {
        WTri {
            tex: TextureId::User(7),
            p: [[0.0, 0.0], [size, 0.0], [0.0, size]],
            uv: [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(0.0, 1.0)],
            col: [Color32::WHITE; 3],
        }
    }

    #[test]
    fn subdivide_keeps_area_and_uv_mapping() {
        let mut out = Vec::new();
        subdivide(tri(100.0), 0, &mut out);
        assert!(out.len() >= 64);
        let area = |t: &WTri| {
            ((t.p[1][0] - t.p[0][0]) * (t.p[2][1] - t.p[0][1])
                - (t.p[2][0] - t.p[0][0]) * (t.p[1][1] - t.p[0][1]))
                .abs()
                * 0.5
        };
        let total: f32 = out.iter().map(area).sum();
        assert!((total - 5000.0).abs() < 0.5, "{total}");
        for t in &out {
            for k in 0..3 {
                // uv stays the linear map of the position (uv = p / 100).
                assert!((t.uv[k].x - t.p[k][0] / 100.0).abs() < 1e-5);
                assert!((t.uv[k].y - t.p[k][1] / 100.0).abs() < 1e-5);
            }
        }
        let mut small = Vec::new();
        subdivide(tri(5.0), 0, &mut small);
        assert_eq!(small.len(), 1);
    }

    fn part(c: [f32; 2]) -> Raised {
        Raised {
            c,
            foot: Footprint::Box { hx: 5.0, hy: 3.0 },
            lift: [7.0, 5.0],
            height: 2.0,
            color: Color32::GRAY,
        }
    }

    #[test]
    fn grid_finds_the_nearest_cap() {
        let parts = [part([0.0, 0.0]), part([10.0, 0.0]), part([-200.0, 50.0])];
        let g = Grid::new(&parts, 500.0, 120.0);
        assert_eq!(g.part_at(&parts, [1.0, 0.0]), Some(0));
        assert_eq!(g.part_at(&parts, [9.0, 1.0]), Some(1));
        assert_eq!(g.part_at(&parts, [-199.0, 54.0]), Some(2));
        assert_eq!(g.part_at(&parts, [100.0, 100.0]), None);
        assert_eq!(g.part_at(&parts, [900.0, 0.0]), None);
    }

    #[test]
    fn split_lifts_only_non_plate_shapes_on_caps() {
        let map = PlateMap {
            plate: Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 250.0)),
            aspect: 4.0,
        };
        let parts = [part([0.0, 0.0])];
        let g = Grid::new(&parts, 500.0, 125.0);
        let mk = |tex: TextureId, at: Pos2| {
            let mut m = Mesh::with_texture(tex);
            for pos in [at, at + vec2(2.0, 0.0), at + vec2(0.0, 2.0)] {
                m.vertices.push(Vertex {
                    pos,
                    uv: WHITE_UV,
                    color: Color32::WHITE,
                });
            }
            m.indices = vec![0, 1, 2];
            ClippedPrimitive {
                clip_rect: Rect::EVERYTHING,
                primitive: Primitive::Mesh(m),
            }
        };
        let plate = TextureId::User(1);
        let centre = pos2(499.0, 124.0);
        let prims = vec![
            mk(plate, centre),
            mk(TextureId::User(2), centre),
            mk(TextureId::User(2), pos2(10.0, 10.0)),
        ];
        let s = split(prims, &map, &[plate], &parts, &g);
        assert_eq!(s.base.len(), 2);
        assert_eq!(s.parts[0].len(), 1);
        assert_eq!(s.parts[0][0].tex, TextureId::User(2));
    }

    #[test]
    fn mesh_out_groups_by_texture_and_projects() {
        let pr = Projector::new(
            &Camera::default(),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 700.0)),
            500.0,
            125.0,
            40.0,
        );
        let mut out = MeshOut::default();
        out.textured(&[tri(10.0), tri(10.0)], 0.0, &pr);
        out.flat(
            &[(
                [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                Color32::RED,
            )],
            &pr,
        );
        out.textured(&[tri(10.0)], 5.0, &pr);
        assert_eq!(out.meshes.len(), 3);
        assert_eq!(out.meshes[0].indices.len(), 6);
        assert_eq!(out.meshes[1].texture_id, TextureId::default());
        assert!(out.meshes.iter().all(|m| m.is_valid()));
    }
}
