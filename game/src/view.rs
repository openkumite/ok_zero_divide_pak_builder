//! Only the displayed stage and two active costumes stay resident.
use crate::{
    Catalog, Pick,
    fight::{Action, Fight, Phase},
    model::Model,
    player::{RECOVER, TAKEOFF},
    settings::Camera,
};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::scene::{self, Light, Scene, Shadow};

fn xyz(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

#[derive(Default)]
pub struct View {
    slots: [Option<Model>; 3],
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
        if let Some(&a) = actors.first() {
            s.shadow = Some(Shadow {
                toward: dir,
                floor: 0.,
                alpha: 0.6,
                around: [a, *actors.last().unwrap_or(&a)].map(|p| xyz(p, 0.).into()),
            });
        }
        for m in self.slots.iter().take(1 + actors.len()).flatten() {
            s.meshes.extend(m.meshes());
        }
        s
    }
    pub fn battle(&mut self, data: &Catalog, picks: [Pick; 2], arena: usize, f: &Fight, aspect: f32) -> Result<Scene> {
        let shot = f.displayed();
        self.stage(data, arena, shot.ticks)?;
        let axis = shot.axis();
        let mut height = 0f32;
        for (i, p) in shot.players.iter().enumerate() {
            let m = self.load(i + 1, &data.model(picks[i]).file)?;
            height = height.max(m.standing_height);
            let sample = |action: Action, frame: u16| -> Result<_> {
                // The takeoff and landing clips have grounded feet. The
                // middle pose follows the simulation's arc for the rest of the jump.
                let landing = p.landing() - 1;
                let recovery = if let Action::Attack(a) = action { a.recovery(p.fighter, frame) } else { None };
                let slot = match (action, recovery) {
                    (Action::Jump, _) if frame < TAKEOFF => 20,
                    (Action::Jump, _) if frame >= landing => 22,
                    (_, Some((slot, _))) => slot,
                    _ => action.slot(p.fighter),
                };
                let n = m
                    .clips
                    .iter()
                    .position(|c| c.slot == slot)
                    .with_context(|| format!("Missing motion {slot} in {}", m.file))?;
                let len = m.clips[n].seconds;
                let time = match (action, slot, recovery) {
                    (Action::Jump, 20, _) => len * frame as f32 / f32::from(TAKEOFF - 1),
                    (Action::Jump, 21, _) => (f32::from(frame - TAKEOFF) / 60.).min(len),
                    (Action::Jump, 22, _) => len * (frame - landing) as f32 / f32::from(RECOVER),
                    (_, _, Some((_, fraction))) => fraction * len,
                    _ => action.time(p.fighter, frame, len),
                };
                Ok((n, time))
            };
            let (n, time) = sample(p.action, p.frame)?;
            let previous = if p.frame < 4 && p.previous.0 != p.action {
                let (old, t) = sample(p.previous.0, p.previous.1)?;
                Some((old, t, (p.frame as f32 + 1.) / 5.))
            } else {
                None
            };
            // The converted skeleton faces +Z in its neutral pose.
            let facing = p.facing(if i == 0 { axis } else { -axis });
            // A hanging body sits outside the floor, its arms over the lip.
            let overhang = match p.action {
                Action::Catch => (p.frame as f32 / 12.).min(1.),
                Action::Hang | Action::Fall => 1.,
                Action::Climb => (1. - p.frame as f32 / 18.).max(0.),
                _ => 0.,
            };
            let at = p.pos - facing * overhang * 0.32;
            let mat = Mat4::from_translation(xyz(at, p.height())) * Mat4::from_rotation_y(facing.x.atan2(facing.y));
            m.blend(mat, Some(n), time, previous, p.armor)?;
        }
        let at = shot.players.map(|p| p.pos);
        let mid = (at[0] + at[1]) * 0.5;
        let gap = at[0].distance(at[1]);
        let edge = shot
            .players
            .iter()
            .map(|p| match p.action {
                Action::Catch => (p.frame as f32 / 18.).min(1.),
                Action::Hang | Action::Fall => 1.,
                Action::Climb => (1. - p.frame as f32 / 30.).max(0.),
                _ => 0.,
            })
            .fold(0f32, f32::max);
        let intro = if let Phase::Ready(n) = f.phase { (n as f32 / 80.).powi(2) } else { 0. };
        let end = if let Phase::Result(n) = f.phase { (n as f32 / 95.).min(1.) } else { 0. };
        let lift = shot.players.iter().map(|p| p.height()).fold(0f32, f32::max);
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
        let angle = f.progress().map_or(0.92 * intro + turn - 0.24 * end, |t| 0.53 - 0.83 * t);
        let orbit = Vec2::from_angle(angle).rotate(axis.perp());
        let center = height * 0.56 + rise * 0.54 - edge * 0.8;
        let eye = xyz(mid + orbit * distance, center - 0.24 + intro * 5.2 + edge * 0.6);
        let mut scene = self.show(eye, xyz(mid, center), &at, shot.ticks);
        if let Some(hit) = shot.impact {
            let glow = Vec3::from(if hit.blocked { [0.30, 0.65, 1.] } else { [1., 0.61, 0.20] });
            let pulse = (1. - hit.age as f32 / 10.).max(0.);
            let color = glow * pulse * pulse * 1.8;
            scene.flash = Some((color.into(), hit.position().into()));
            scene.flash_radius = if hit.heavy { 1.48 } else { 0.96 };
        }
        scene::show(Some(scene.clone()));
        Ok(scene)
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
