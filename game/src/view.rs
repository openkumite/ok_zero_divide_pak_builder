//! Only the displayed stage and two active costumes stay resident.
use crate::{
    Catalog, Pick,
    fight::{Action, Fight, Phase},
    model::Model,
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
                let slot = match (action, frame) {
                    (Action::Jump, 0..=7) => 20,
                    (Action::Jump, 38..) => 22,
                    _ => action.slot(p.fighter),
                };
                let n = m
                    .clips
                    .iter()
                    .position(|c| c.slot == slot)
                    .with_context(|| format!("Missing motion {slot} in {}", m.file))?;
                let len = m.clips[n].seconds;
                let time = match (action, slot) {
                    (Action::Jump, 20) => len * frame as f32 / 7.,
                    (Action::Jump, 22) => len * (frame - 38) as f32 / 10.,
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
        // Frame both players, leaving the upper part of the picture free for the HUD.
        let jump = shot.players.iter().any(|p| p.air != 0);
        let rise = if jump { lift * 1.35 } else { lift };
        let distance =
            ((gap + 2.55) / (aspect * 0.60)).max(height * 2.18 + gap * 0.22 + rise * 1.95) + edge * 2.5 + intro * 1.2;
        let distance = if f.wide { distance * 1.25 } else { distance };
        let angle = f.progress().map_or(0.40 * intro - 0.24 * end, |t| 0.53 - 0.83 * t);
        let orbit = Vec2::from_angle(angle).rotate(axis.perp());
        let eye =
            xyz(mid + orbit * distance, height * 0.56 + rise * 0.48 + 0.10 * distance + intro * 1.25 - edge * 0.73);
        let mut scene = self.show(eye, xyz(mid, height * 0.54 + rise * 0.53 - edge * 0.8), &at, shot.ticks);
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

    pub fn lineup(
        &mut self,
        data: &Catalog,
        picks: [Pick; 2],
        arena: usize,
        tick: u32,
        aspect: f32,
        both: bool,
    ) -> Result<()> {
        self.stage(data, arena, tick)?;
        let positions = if both { [Vec2::new(-1.55, 0.), Vec2::new(1.55, 0.)] } else { [Vec2::ZERO; 2] };
        let count = if both { 2 } else { 1 };
        let mut height = 2.2f32;
        for i in 0..count {
            let model = self.load(i + 1, &data.model(picks[i]).file)?;
            height = height.max(model.standing_height);
            let spin = (tick as f32 * 0.016).sin() * 0.17;
            let yaw = if both { if i == 0 { 0.83 + spin } else { -0.83 - spin } } else { 0.52 + spin };
            let mat = Mat4::from_translation(xyz(positions[i], 0.)) * Mat4::from_rotation_y(yaw);
            let seconds = model.clips[0].seconds.max(0.01);
            model.pose(mat, Some(0), (tick as f32 / 60.) % seconds)?;
        }
        let d = (height * 3.45).max(5.8 / (aspect * 0.59));
        let center = height * 0.265;
        let scene = self.show(Vec3::new(0., center + 0.48, d), Vec3::new(0., center, 0.), &positions[..count], tick);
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
