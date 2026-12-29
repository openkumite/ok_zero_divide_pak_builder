//! Only the displayed stage and the active costumes stay resident.
use crate::{
    Catalog, Pick,
    fight::{Fight, Phase, Snapshot},
    model::Model,
    player::{Ledge, MOST, Player},
    rules::UNIT,
    settings::Camera,
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::scene::{self, Light, Scene, Shadow};

fn xyz(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// How far a fighter is over the ring's edge, from 0 to 1.
fn overhang(p: &Player, mix: f32) -> f32 {
    let tick = f32::from(p.tick) - 1. + mix;
    match p.ledge {
        _ if p.out => (tick / 9.).clamp(0., 1.),
        Some(Ledge::Grab) => (tick / 9.).clamp(0., 1.),
        Some(Ledge::Hang) => 1.,
        Some(Ledge::Climb(_)) => (1. - tick / 15.).clamp(0., 1.),
        None => 0.,
    }
}

#[derive(Default)]
pub struct View {
    slots: [Option<Model>; 1 + MOST],
    /// Where the camera looks and from how far, while it follows more than two.
    seen: Option<(Vec2, f32)>,
}

impl View {
    pub fn load(&mut self, slot: usize, file: &str) -> Result<&mut Model> {
        let entry = &mut self.slots[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            *entry = None;
            *entry = Some(Model::load(file, slot as u32)?);
        }
        entry.as_mut().context("Missing model")
    }
    fn stage(&mut self, data: &Catalog, arena: usize, clock: u32) -> Result<()> {
        let m = self.load(0, &data.arenas[arena].file)?;
        if let Some(c) = m.clips.first() {
            m.pose(Mat4::IDENTITY, Some(0), (clock as f32 / 60.) % c.seconds.max(0.01))?;
        }
        Ok(())
    }
    fn show(&self, eye: Vec3, aim: Vec3, actors: &[Vec2], tick: u32) -> Scene {
        let mut s = Scene::new(eye.into(), aim.into(), 0.64);
        s.background = Some([9, 14, 27]);
        s.tick = tick;
        s.ambient = [0.70, 0.72, 0.77];
        s.fill = [0.08, 0.08, 0.08];
        let dir = [0.32, 0.84, 0.43];
        s.lights[0] = Light { toward: dir, color: [0.51, 0.46, 0.41] };
        s.lights[1] = Light { toward: [-0.6, 0.45, -0.65], color: [0.24, 0.31, 0.48] };
        let corner = |pick: fn(Vec2, Vec2) -> Vec2| actors.iter().copied().reduce(pick);
        if let (Some(a), Some(b)) = (corner(Vec2::min), corner(Vec2::max)) {
            // Two are the corners themselves.
            let [a, b] = if actors.len() < 3 { [actors[0], *actors.last().unwrap_or(&a)] } else { [a, b] };
            s.shadow = Some(Shadow { toward: dir, floor: 0., alpha: 0.6, around: [a, b].map(|p| xyz(p, 0.).into()) });
        }
        for m in self.slots.iter().take(1 + actors.len()).flatten() {
            s.meshes.extend(m.meshes());
        }
        s
    }
    pub fn battle(&mut self, data: &Catalog, picks: &[Pick], arena: usize, f: &Fight, aspect: f32) -> Result<Scene> {
        let shot = f.displayed();
        self.stage(data, arena, shot.ticks)?;
        let mut height = 0f32;
        let mut at = vec![Vec2::ZERO; shot.players.len()];
        let mut lift = 0f32;
        for (i, p) in shot.players.iter().enumerate() {
            let m = self.load(i + 1, &data.model(picks[i]).file)?;
            height = height.max(m.standing_height);
            let place = |p: &Player, mix: f32| {
                let (pos, height, turn) = p.placed(mix);
                // The hands reach over the lip, the body hangs outside it.
                let pos = if p.ledge.is_some() {
                    pos - Vec2::new(turn.sin(), turn.cos()) * overhang(p, mix) * 0.3
                } else {
                    pos
                };
                Mat4::from_translation(xyz(pos, height)) * Mat4::from_rotation_y(turn)
            };
            let held = shot.holds.iter().flatten().find(|h| h.by == i || h.on == i);
            if let Some((h, t)) = held.and_then(|h| Some((h, h.shown(shot.mix)?))) {
                // Both play the throw around the thrower.
                let throw = f.throws[h.by][h.on].get(h.throw).context("Missing throw")?;
                let track = &throw.tracks[usize::from(i != h.by)];
                let poses = [track.pose(t as u16), track.pose(t as u16 + 1)];
                let mat = place(&shot.players[h.by], 1.);
                m.throw(mat, poses, t.fract(), p.armor)?;
                let root = poses[0].first().map_or(Vec3::ZERO, |b| Vec3::from([b[4], b[5], b[6]].map(f32::from)));
                let spot = mat.transform_point3(root * UNIT);
                at[i] = Vec2::new(spot.x, spot.z);
                continue;
            }
            at[i] = p.placed(shot.mix).0;
            lift = lift.max(p.placed(shot.mix).1);
            let clip = |slot: u16| {
                m.clips
                    .iter()
                    .position(|c| c.slot == slot)
                    .with_context(|| format!("Missing motion {slot} in {}", m.file))
            };
            let rules = &f.rules[i];
            let slot = rules.get(p.id).and_then(|m| rules.clip(m)).context("Missing move")?.slot;
            let n = clip(slot)?;
            let (from, to) = (f32::from(p.since), f32::from(p.frame));
            let time = ((from + (to - from) * shot.mix) / 30.).min(m.clips[n].seconds);
            let mix = (f32::from(p.tick) - 1. + shot.mix).max(0.) / 3.;
            let previous = match p.previous {
                Some((slot, frame)) if mix < 1. => Some((clip(slot)?, f32::from(frame) / 30., mix)),
                _ => None,
            };
            m.blend(place(p, shot.mix), Some(n), time, previous, p.armor)?;
        }
        let mut scene = if at.len() > 2 {
            self.among(f, &shot, &at, height, lift.max(0.), aspect)
        } else {
            self.between(f, &shot, &at, height, lift, aspect)
        };
        if let Some(hit) = shot.impact {
            let glow = Vec3::from(if hit.blocked { [0.30, 0.65, 1.] } else { [1., 0.61, 0.20] });
            let pulse = (1. - hit.age as f32 / 10.).max(0.);
            let color = glow * pulse * pulse * 1.8;
            scene.flash = Some((color.into(), hit.point.into()));
            scene.flash_radius = if hit.heavy { 1.48 } else { 0.96 };
        }
        scene::show(Some(scene.clone()));
        Ok(scene)
    }
    /// The picture of three or four: from higher, to tell who stands behind whom.
    fn among(&mut self, f: &Fight, shot: &Snapshot, at: &[Vec2], height: f32, rise: f32, aspect: f32) -> Scene {
        let mut shown: Vec<_> = (0..at.len()).filter(|&i| shot.players[i].alive()).map(|i| at[i]).collect();
        if shown.is_empty() {
            shown = at.to_vec();
        }
        let (axis, deep) = (shot.axis, shot.axis.perp());
        let range = |v: Vec2| {
            let along = shown.iter().map(|p| p.dot(v));
            (along.clone().fold(f32::MAX, f32::min), along.fold(f32::MIN, f32::max))
        };
        let ((left, right), (far, near)) = (range(axis), range(deep));
        let intro = if let Phase::Ready(n) = f.phase { (n as f32 / 80.).powi(2) } else { 0. };
        let zoom = if f.camera == Camera::Wide { 1.25 } else { 1. };
        let middle = axis * (left + right) * 0.5 + deep * (far + near) * 0.5;
        let need = ((right - left + 2.9) / (aspect * 0.62)).max(height * 2.3 + rise * 1.5) + (near - far) * 0.62;
        // Those who fall out of the match let the camera go to the others, but not at once.
        let (mid, distance) = match self.seen.filter(|_| intro == 0.) {
            Some((mid, distance)) => (mid.lerp(middle, 0.08), distance + (need * zoom - distance) * 0.08),
            None => (middle, need * zoom),
        };
        self.seen = Some((mid, distance));
        let distance = distance + intro * 4.;
        let angle = f.progress().map_or(0.7 * intro, |t| 0.4 - 0.6 * t);
        let orbit = Vec2::from_angle(angle).rotate(deep);
        let center = height * 0.5 + rise * 0.4;
        let eye = xyz(mid + orbit * distance * 0.94, center + 0.5 + distance * 0.3 + intro * 3.);
        self.show(eye, xyz(mid, center), at, shot.ticks)
    }
    fn between(&self, f: &Fight, shot: &Snapshot, at: &[Vec2], height: f32, lift: f32, aspect: f32) -> Scene {
        let axis = shot.axis;
        let mid = (at[0] + at[1]) * 0.5;
        let gap = at[0].distance(at[1]);
        let over = [0, 1].map(|i| overhang(&shot.players[i], shot.mix));
        let edge = over[0].max(over[1]);
        // Seen from outside the ring, a fighter below its edge is not behind the floor.
        let side = (over[0] - over[1]) * (at[1] - at[0]).dot(axis).signum() * 1.05;
        let intro = if let Phase::Ready(n) = f.phase { (n as f32 / 80.).powi(2) } else { 0. };
        let end = if let Phase::Result(n) = f.phase { (n as f32 / 95.).min(1.) } else { 0. };
        // Keep the horizon low and widen the shot smoothly for aerial play.
        let rise = lift.max(0.);
        let distance =
            ((gap + 2.15) / (aspect * 0.62)).max(height * 1.97 + gap * 0.13 + rise * 1.84) + edge * 2.5 + intro * 4.4;
        let t = shot.ticks.saturating_sub(80) as f32;
        let fade = (t / 45.).min(1.);
        let (turn, zoom) = match f.camera {
            Camera::Normal => (0., 1.),
            Camera::Wide => (0., 1.25),
            Camera::Player => (1.18 * fade, 1. + 0.09 * fade),
            Camera::Rolling => ((t * 0.010).sin() * 0.74, 1. + 0.19 * (t * 0.005).sin().abs()),
            Camera::Switch => (if f.round.is_multiple_of(2) { 0.41 * fade } else { -0.41 * fade }, 1.),
        };
        let distance = distance * zoom;
        let angle = side + f.progress().map_or(0.92 * intro + turn - 0.24 * end, |t| 0.53 - 0.83 * t);
        let orbit = Vec2::from_angle(angle).rotate(axis.perp());
        let center = height * 0.56 + rise * 0.54 - edge * 0.8;
        let eye = xyz(mid + orbit * distance, center - 0.24 + intro * 5.2 + edge * 0.6);
        self.show(eye, xyz(mid, center), at, shot.ticks)
    }

    /// Put the two unskinned busts on a common plane in the UI safe area.
    /// A shallow field of view keeps both portraits front-facing off axis.
    pub fn portraits(
        &mut self,
        data: &Catalog,
        picks: [Pick; 2],
        locked: [bool; 2],
        ticks: [u32; 2],
        aspect: f32,
        duel: bool,
    ) -> Result<()> {
        let units = (aspect * 540. / 960.).min(1.);
        let mut scene = Scene::new([0., 0., 4000.], [0., 0., 0.], 2. * (270f32 / 4000.).atan());
        scene.background = Some([24, 32, 43]);
        scene.clip = [3000., 5000.];
        scene.ambient = [0.82, 0.85, 0.89];
        scene.lights[0] = Light { toward: [0.34, 0.75, 0.56], color: [0.45, 0.43, 0.42] };
        scene.lights[1] = Light { toward: [-0.87, 0.28, -0.4], color: [0.29, 0.36, 0.48] };
        for (i, pick) in picks.into_iter().enumerate().take(if duel { 2 } else { 1 }) {
            let tick = ticks[i];
            let dir = if i == 0 { 1. } else { -1. };
            let angle = if locked[i] { 0. } else { dir * (0.45 + tick as f32 * 0.021) };
            let anchor = Vec3::new(-245. * dir, 64., 0.);
            let model = if pick.id < crate::STANDARD {
                let m = self.load(i + 1, data.portrait(pick.id)?)?;
                // Each bust has a different origin relative to its shoulders.
                let (center, scale) = [
                    (-0.55, 82.),
                    (0.64, 46.),
                    (-0.73, 70.),
                    (-0.57, 69.),
                    (0.18, 69.),
                    (0.65, 69.),
                    (0.15, 62.),
                    (0.44, 74.),
                ][pick.id];
                let mat = Mat4::from_scale(Vec3::splat(units))
                    * Mat4::from_translation(anchor)
                    * Mat4::from_rotation_y(angle)
                    * Mat4::from_scale(Vec3::splat(scale))
                    * Mat4::from_translation(Vec3::new(0., -center, 0.));
                m.pose(mat, None, 0.)?;
                m
            } else {
                let m = self.load(i + 1, &data.model(pick).file)?;
                let mat = Mat4::from_scale(Vec3::splat(units))
                    * Mat4::from_translation(anchor - Vec3::Y * 110.)
                    * Mat4::from_rotation_y(angle)
                    * Mat4::from_scale(Vec3::splat(215. / m.standing_height));
                m.pose(mat, Some(0), (tick as f32 / 60.) % m.clips[0].seconds.max(0.01))?;
                m
            };
            scene.meshes.extend(model.meshes());
        }
        scene::show(Some(scene));
        Ok(())
    }
    pub fn preview(
        &mut self,
        data: &Catalog,
        arena: usize,
        who: Option<Pick>,
        clip: usize,
        clock: u32,
        camera: [f32; 3],
    ) -> Result<u16> {
        self.stage(data, arena, clock)?;
        let [yaw, mut distance, mut offset] = camera;
        let mut center = 0.;
        let mut slot = 0;
        let actors: &[Vec2] = if let Some(pick) = who {
            let def = data.model(pick);
            let model = self.load(1, &def.file)?;
            let scale = model.standing_height / 2.2;
            center = model.standing_height * 0.51;
            distance *= scale;
            offset *= scale;
            ensure!(model.clips.len() == def.clips, "Wrong motion count");
            let c = model.clips.get(clip).context("Missing clip")?;
            slot = c.slot;
            model.pose(Mat4::IDENTITY, Some(clip), (clock as f32 / 60.) % c.seconds.max(0.01))?;
            &[Vec2::ZERO]
        } else {
            &[]
        };
        let direction = Vec2::from_angle(yaw);
        let mid = direction.perp() * offset;
        let aim = xyz(mid, center);
        let height = if who.is_some() { center + 0.35 } else { 6.2 };
        scene::show(Some(self.show(xyz(mid + direction * distance, height), aim, actors, clock)));
        Ok(slot)
    }
}
