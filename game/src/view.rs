//! Only the displayed stage and two active costumes stay resident.
use crate::{Catalog, Pick, fight::Fight, model::Model};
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
        scene::show(Some(s.clone()));
        s
    }
    pub fn battle(&mut self, data: &Catalog, picks: [Pick; 2], arena: usize, f: &Fight, aspect: f32) -> Result<Scene> {
        self.stage(data, arena, f.ticks)?;
        let axis = f.axis();
        let mut height = 0f32;
        for (i, p) in f.players.iter().enumerate() {
            let m = self.load(i + 1, &data.model(picks[i]).file)?;
            height = height.max(m.standing_height);
            let slot = p.action.slot(p.fighter);
            let n = m
                .clips
                .iter()
                .position(|c| c.slot == slot)
                .with_context(|| format!("Missing motion {slot} in {}", m.file))?;
            let time = p.action.time(p.fighter, p.frame, m.clips[n].seconds);
            // The converted skeleton faces +Z in its neutral pose.
            let facing = p.facing(if i == 0 { axis } else { -axis });
            let mat = Mat4::from_translation(xyz(p.pos, 0.)) * Mat4::from_rotation_y(facing.x.atan2(facing.y));
            m.pose(mat, Some(n), time)?;
        }
        let at = f.players.map(|p| p.pos);
        let mid = (at[0] + at[1]) * 0.5;
        let gap = at[0].distance(at[1]);
        let distance = ((gap + 2.55) / (aspect * 0.60)).max(height * 2.18 + gap * 0.22);
        let eye = xyz(mid + axis.perp() * distance, height * 0.56 + 0.10 * distance);
        Ok(self.show(eye, xyz(mid, height * 0.51), &at, f.ticks))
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
        self.show(xyz(mid + direction * distance, height), aim, actors, clock);
        Ok(slot)
    }
}
