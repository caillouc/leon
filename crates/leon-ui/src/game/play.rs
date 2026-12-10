//! A game frame by frame (GAME-1): the ground read again from the last
//! frame when it changed, the world moved on, the animation fed with what
//! happened. Everything a frame draws lives here, shared with the paint
//! closure, so nothing is cloned per frame.

use gpui::Scene;

use super::body::Powers;
use super::build::{Builder, Prim};
use std::f32::consts::PI;

use super::fx::{Emitter, Fx, GHOST_SPEED, Ghost};
use super::ground::Ground;
use super::pose::{Pose, Shape, State};
use super::rect::Rect;
use super::scene::{self, Shapes};
use super::tuning::{MAX_FRAME, RUN};
use super::world::{Event, NEXT_GOAL, Power, World};
use crate::game::Weight;

/// How long a destination takes to pop in, and to celebrate once reached.
pub(crate) const POP_TIME: f32 = 0.35;

#[derive(Debug)]
pub(crate) struct Play {
    pub world: World,
    pub fx: Fx,
    pub pose: Pose,
    pub ground: Ground,
    /// Where the game's words were drawn last: not ground.
    pub words: Vec<Rect>,
    previous: Ground,
    prims: Vec<Prim>,
    last_prims: Vec<Prim>,
    builder: Builder,
    solids: Vec<Rect>,
}

impl Play {
    /// A game on the frame `scene` (`scale` device pixels a logical one,
    /// a window `size`).
    pub(crate) fn new(
        frame: (&Scene, f32, (f32, f32)),
        shapes: &Shapes,
        seed: u64,
        (still, alone): (bool, Option<Powers>),
    ) -> Self {
        let (scene, scale, (width, height)) = frame;
        let (mut builder, mut prims, mut solids) = (Builder::default(), Vec::new(), Vec::new());
        scene::read(scene, scale, (&[], shapes), &mut prims);
        builder.build(&prims, width, height, &mut solids);
        let mut ground = Ground::new(width, height);
        ground.rebuild(width, height, &solids);
        ground.set_open(&builder.open);
        ground.set_objects(shapes.objects());
        let mut play = Self {
            world: match alone {
                Some(powers) => World::alone(&ground, seed, still, powers),
                None => World::new(&ground, seed, still),
            },
            fx: Fx::new(still, seed.rotate_left(17)),
            pose: Pose::new(),
            ground,
            words: Vec::new(),
            previous: Ground::new(width, height),
            prims: Vec::new(),
            last_prims: prims,
            builder,
            solids,
        };
        // Its first events: it pops in.
        let middle = play.world.body.rect().centre();
        play.fx.react(&play.world.events, 0., middle);
        play.pose.react(&play.world.events, 0., (1., false));
        play
    }

    /// Reads the last frame; when it differs from the one before, builds
    /// the ground again and tells the world. Whether it changed.
    pub(crate) fn read(
        &mut self,
        scene: &Scene,
        scale: f32,
        (width, height): (f32, f32),
        shapes: &Shapes,
    ) -> bool {
        scene::read(scene, scale, (&self.words, shapes), &mut self.prims);
        let same_size =
            (self.ground.width - width).abs() < 0.01 && (self.ground.height - height).abs() < 0.01;
        if same_size && self.prims == self.last_prims {
            return false;
        }
        self.builder
            .build(&self.prims, width, height, &mut self.solids);
        std::mem::swap(&mut self.ground, &mut self.previous);
        self.ground.rebuild(width, height, &self.solids);
        self.ground.set_open(&self.builder.open);
        self.ground.set_objects(shapes.objects());
        std::mem::swap(&mut self.prims, &mut self.last_prims);
        self.world.ground_changed(&self.previous, &self.ground);
        true
    }

    /// Reads `scene` and builds its ground, timing each, without
    /// keeping them: the preview's benchmark.
    #[cfg(feature = "preview")]
    pub(crate) fn time_ground(
        &mut self,
        scene: &Scene,
        scale: f32,
        (width, height): (f32, f32),
    ) -> (std::time::Duration, std::time::Duration, usize, usize) {
        let started = std::time::Instant::now();
        scene::read(
            scene,
            scale,
            (&self.words, &Shapes::default()),
            &mut self.prims,
        );
        let read = started.elapsed();
        let started = std::time::Instant::now();
        let mut solids = Vec::new();
        self.builder.build(&self.prims, width, height, &mut solids);
        self.ground.rebuild(width, height, &solids);
        (read, started.elapsed(), self.prims.len(), solids.len())
    }

    /// Moves everything on by a frame of `seconds`.
    pub(crate) fn advance(&mut self, seconds: f32) {
        let seconds = seconds.clamp(0., MAX_FRAME);
        let side = self.world.body.side();
        self.world.frame(seconds, &self.ground);
        let now = self.world.clock;
        let middle = self.world.body.rect().centre();
        self.fx.react(&self.world.events, now, middle);
        // Shrunk or grown back: a sparkle all round.
        if (self.world.body.side() - side).abs() > f32::EPSILON {
            self.fx.burst(now, middle, Power::Small, 12, (0., PI));
        }
        let body = &self.world.body;
        self.pose
            .react(&self.world.events, now, (body.facing, body.grounded()));
        self.pose.update(&self.world.body, seconds);
        let body = &self.world.body;
        let fast = body.dashing() || body.vx.hypot(body.vy) > GHOST_SPEED;
        let ghost = fast.then(|| Ghost {
            born: now,
            at: self.world.drawn_at(),
            shape: self.shape(),
            dash: body.dashing(),
        });
        let running = body.grounded() && body.vx.abs() > 0.9 * RUN;
        let (half, feet) = (body.side() / 2., body.y + body.side());
        let puff = if body.sliding() {
            // Against the wall, at its feet.
            Some((body.x + half + body.facing * half, feet))
        } else if body.jetting() {
            // The jet pack's exhaust, under it.
            Some((body.x + half, feet))
        } else {
            running.then_some((body.x + half - body.facing * 4., feet))
        };
        let power = if body.dashing() {
            Some(Power::Dash)
        } else if body.jetting() {
            Some(Power::Jet)
        } else if body.gliding() {
            Some(Power::Glide)
        } else {
            body.sliding().then_some(Power::Wall)
        };
        let sparks = power.map(|power| Emitter {
            power,
            middle: body.rect().centre(),
            half,
            facing: body.facing,
        });
        self.fx.trail(now, ghost, puff, sparks);
    }

    /// Whether the square is hidden: under a drawer's or a dialog's
    /// scrim, out of its panels.
    pub(crate) fn hidden(&self) -> bool {
        !self.ground.shown(&self.world.body.rect())
    }

    /// Where the square stands, for the flow diagram: the middle of its
    /// feet while on the ground, and a landing's impact this frame.
    pub(crate) fn weight(&self) -> Weight {
        let body = &self.world.body;
        let r = body.rect();
        let landed = self.world.events.iter().find_map(|e| match e {
            Event::Landed { impact, .. } => Some(*impact),
            _ => None,
        });
        Weight {
            at: body.grounded().then_some((r.x + r.w / 2., r.bottom())),
            landed: landed.unwrap_or(0.),
        }
    }

    /// The square's shape now.
    pub(crate) fn shape(&self) -> Shape {
        let body = &self.world.body;
        let idle = body.grounded() && body.vx == 0. && !self.world.input.any();
        let middle = body.rect().centre().0;
        let teeter = idle
            && body
                .support()
                .is_some_and(|s| middle < s.x || middle > s.right());
        let state = State {
            idle,
            teeter,
            gliding: body.gliding(),
        };
        let mut shape = self
            .pose
            .shape(self.world.clock, state, self.world.quitting);
        // Standing: drawn lifted just enough that no turned corner goes
        // under what it stands on.
        if body.grounded() {
            shape.lift = shape.reach_below();
        }
        shape
    }

    /// Whether the next frame must come at once: something moves, an
    /// effect or a spring runs, a power counts down, a destination pops
    /// in or celebrates. Otherwise only the flag waves, slowly enough
    /// for a few frames a second.
    pub(crate) fn busy(&self) -> bool {
        let now = self.world.clock;
        let moving = self.world.moving() || self.fx.alive(now) || !self.pose.settled();
        if !self.world.in_game() {
            // Leon alone: frames only while something moves.
            return moving;
        }
        moving
            || self.world.active().next().is_some()
            || self.world.goal_time.is_some()
            || now < self.world.goal_since + super::paint::HINT.0
            || self
                .world
                .reached_goal
                .is_some_and(|(_, at)| now < at + NEXT_GOAL)
            || now < 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::{Play, Shapes};
    use crate::game::{Key, Rect, test_support};
    use gpui::Scene;

    #[test]
    fn a_jump_takes_weight_off_the_floor_until_landing() {
        let mut play = Play::new(
            (&Scene::default(), 1., (800., 500.)),
            &Shapes::default(),
            5,
            (false, Some(super::Powers::default())),
        );
        play.ground = test_support::ground(&[]);
        play.world.body = test_support::standing(350., test_support::ON_FLOOR, &play.ground);
        assert!(play.weight().at.is_some());
        play.world.press(Key::Jump);
        play.advance(1. / 60.);
        assert!(play.weight().at.is_none());
        assert!(play.busy());
        assert!(!play.hidden());
        play.world.release(Key::Jump);
        let mut landed = false;
        for _ in 0..180 {
            play.advance(1. / 60.);
            let weight = play.weight();
            if weight.landed > 0. {
                assert!(weight.at.is_some());
                landed = true;
            }
        }
        assert!(landed);
        assert!(!play.busy());
        assert!(play.shape().scale > 0.);
    }

    #[test]
    fn ground_is_rebuilt_only_when_a_box_moves_or_the_window_changes_size() {
        let scene = Scene::default();
        let mut shapes = Shapes {
            area: Some(Rect::new(0., 0., 800., 500.)),
            boxes: vec![(42, Rect::new(30., 160., 120., 40.))],
            ..Shapes::default()
        };
        let size = (800., 500.);
        let mut play = Play::new((&scene, 1., size), &shapes, 2, (true, None));
        assert!(!play.read(&scene, 1., size, &shapes));
        shapes.boxes[0].1.x += 50.;
        assert!(play.read(&scene, 1., size, &shapes));
        assert_eq!(play.ground.object(42), Some(shapes.boxes[0].1));
        assert!(!play.read(&scene, 1., size, &shapes));
        assert!(play.read(&scene, 1., (960., 600.), &shapes));
        assert!(!play.read(&scene, 1., (960., 600.), &shapes));
    }
}
