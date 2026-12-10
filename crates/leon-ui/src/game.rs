//! The game over the whole interface (GAME-1): a small square the user
//! runs, jumps and dashes with on what the window shows. Its ground is
//! read each frame from GPUI's last frame (`Window::rendered_scene`, made
//! public in the vendored `gpui-pre`, decision I37), so it follows the
//! interface as agents write. Nothing of this runs when no game is open.
//!
//! The rules are pure (`rect`, `ground`, `build`, `input`, `body`,
//! `place`, `world`, `fx`, `pose`); `scene` reads GPUI's frame, `play`
//! runs a frame, `paint` draws, and this file is the view: drawn by the
//! window's root beside the cached workspace (`shell`), so a game frame
//! draws the overlay alone. Frames come one after the other while
//! something moves, a few a second otherwise, none while Leon is not the
//! active window.

mod alone;
#[cfg(test)]
mod alone_tests;
mod body;
#[cfg(test)]
mod body_tests;
mod build;
#[cfg(test)]
mod build_tests;
mod card;
mod card_view;
mod collide;
#[cfg(test)]
mod dash_tests;
#[cfg(test)]
mod drop_tests;
mod follow;
#[cfg(test)]
mod fuzz_tests;
mod fx;
#[cfg(test)]
mod fx_tests;
mod ground;
mod hud;
mod input;
mod keep;
#[cfg(test)]
mod keep_tests;
mod lift;
mod marks;
mod paint;
#[cfg(test)]
mod pickups_tests;
mod place;
mod placing;
mod play;
mod pose;
mod power;
#[cfg(test)]
mod powers_tests;
mod rect;
mod rng;
mod scene;
#[cfg(test)]
mod small_jet_tests;
#[cfg(test)]
mod solid_tests;
#[cfg(test)]
mod test_support;
mod timer;
mod tuning;
mod world;
#[cfg(test)]
mod world_tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, EventEmitter, IntoElement, Pixels, Render, Task, Window, canvas, div,
    prelude::*,
};

pub(crate) use rect::Rect;
pub(crate) use scene::Shapes;

/// What the views tell the game of what they draw (the flow diagram's area
/// and boxes), refilled each time the workspace draws.
pub(crate) type Objects = Rc<RefCell<Shapes>>;
pub(crate) use alone::powers_of;
pub(crate) use input::Key;
use leon_domain::CompanionPower;
use power::Powers;

/// What the workspace keeps between games, in memory only: the best
/// score since Leon started, what the views tell the game of what they
/// draw, where the game's card was last dropped.
#[derive(Debug, Clone, Default)]
pub(crate) struct Kept {
    /// The best streak, as kept across restarts and beaten since.
    pub best: Rc<Cell<u32>>,
    /// Where the main pane is, as last drawn: Leon alone in it scrolls
    /// its view (GAME-2).
    pub main: crate::widgets::Area,
    pub objects: Objects,
    pub card_at: Rc<Cell<Option<(f32, f32)>>>,
}

use play::Play;

/// Between frames while nothing moves but the flag: about 30 a second.
const IDLE: Duration = Duration::from_millis(33);
/// Between frames while Leon alone rests (GAME-2): about 25 a second, for
/// its breathing, blinks and glances.
const IDLE_ALONE: Duration = Duration::from_millis(40);

/// When the next frame comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pace {
    /// At once: something moves.
    Now,
    /// After a while: only the idle life goes on.
    After(Duration),
    /// None: the window is not the active one, or Leon is hidden.
    Still,
}

/// The next frame's pace: at once while something moves (or the game
/// folds away); at rest, `IDLE` in the game, `IDLE_ALONE` for Leon alone;
/// none unless `seen`: the window active, Leon not hidden under a drawer
/// or a dialog.
pub(crate) fn pace(busy: bool, alone: bool, seen: bool) -> Pace {
    if busy {
        Pace::Now
    } else if !seen {
        Pace::Still
    } else {
        Pace::After(if alone { IDLE_ALONE } else { IDLE })
    }
}

/// The app's zoom in `window` (1 at 100 %): its rem over 16 px.
pub(crate) fn zoom(window: &Window) -> f32 {
    f32::from(window.rem_size()) / 16.
}

/// The game is over, folded away: it can go.
pub(crate) struct Finished;

/// The best streak of flags was just beaten: this many (GAME-1).
pub(crate) struct Best(pub u32);

/// An open game: the overlay's view.
pub(crate) struct Game {
    play: Rc<RefCell<Play>>,
    last: Instant,
    /// The best score, what the views say of what they draw (as of the
    /// frame the game reads), where the card was dropped.
    kept: Kept,
    /// The game's card: where it is, folded or not, held or not…
    card: card::Card,
    /// …and where it was drawn last.
    drawn: Rc<Cell<Option<Rect>>>,
    /// The powers Leon has when out on its own (GAME-2), and whether this
    /// game began as Leon alone: ending it brings Leon alone back.
    alone: (Powers, bool),
    /// Where the square last said it stood, for the flow diagram.
    weight: Option<(f32, f32)>,
    /// The next idle frame, while one is waited for.
    wake: Option<Task<()>>,
    /// Leon alone's scroll still to do, in pixels (up when positive), and
    /// when its last slice went (GAME-2).
    scroll: (f32, Instant),
    _activation: gpui::Subscription,
    /// The preview's debug shot outlines the ground (never in the app).
    #[cfg(feature = "preview")]
    pub(crate) show_ground: bool,
    /// The preview's hidden window is never the active one: it draws its
    /// frames itself, each moving the game on.
    #[cfg(feature = "preview")]
    pub(crate) driven: bool,
}

/// Where the square stands (window pixels, the middle of its feet), `None`
/// in the air; `landed` the impact of a landing just now (0 to 1, 0 for
/// none). The workspace hands it to the flow diagram, which weighs on the
/// box under it (GAME-1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Weight {
    pub at: Option<(f32, f32)>,
    pub landed: f32,
}

impl Weight {
    /// The square stands nowhere: in the air, or the game is over.
    pub(crate) const NONE: Self = Self {
        at: None,
        landed: 0.,
    };
}

impl EventEmitter<Finished> for Game {}
impl EventEmitter<Best> for Game {}
impl EventEmitter<Weight> for Game {}

impl Game {
    /// Opens a game on what `window` shows, the square at a starting
    /// point picked at random on it.
    /// `alone`: Leon on its own (GAME-2), with these powers always on.
    pub(crate) fn start(
        kept: Kept,
        alone: Option<&[CompanionPower]>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Entity<Self> {
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_secs() ^ u64::from(d.subsec_nanos()));
        let frame = (
            window.rendered_scene(),
            window.scale_factor(),
            (width, height),
        );
        let card = card::Card::new(kept.card_at.get());
        // Where the card will be: no start, flag or power-up under it.
        let zoom = zoom(window);
        let size = (card::WIDTH * zoom, card::HEIGHT * zoom);
        let (x, y) = card.corner((width, height), size, card_view::card_top(window));
        let mut shapes = kept.objects.borrow().clone();
        shapes.card = Some(Rect::new(x, y, size.0, size.1));
        shapes.zoom = zoom;
        let powers = powers_of(alone.unwrap_or_default());
        let play = Play::new(
            frame,
            &shapes,
            seed,
            (cx.reduce_motion(), alone.map(|_| powers)),
        );
        cx.new(|cx| Self {
            play: Rc::new(RefCell::new(play)),
            last: Instant::now(),
            kept,
            card,
            drawn: Rc::default(),
            alone: (powers, false),
            weight: None,
            wake: None,
            scroll: (0., Instant::now()),
            // Back in the window: frames again.
            _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            #[cfg(feature = "preview")]
            show_ground: false,
            #[cfg(feature = "preview")]
            driven: false,
        })
    }

    /// A key of the game went down.
    pub(crate) fn press(&mut self, key: Key, cx: &mut Context<Self>) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            play.world.press(key);
        }
        cx.notify();
    }

    pub(crate) fn release(&mut self, key: Key) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            play.world.release(key);
        }
    }

    /// Ends the game, whatever it is doing; it folds away, then says so.
    /// A game that began as Leon alone ends into Leon alone, where it is.
    pub(crate) fn quit(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            let (powers, came_alone) = self.alone;
            if came_alone && play.world.in_game() {
                play.world.leave_game(powers);
                self.alone.1 = false;
            } else {
                play.world.quit();
            }
        }
        cx.notify();
    }

    /// Whether it is Leon out on its own, not the game (GAME-2).
    pub(crate) fn is_alone(&self) -> bool {
        self.play
            .try_borrow()
            .is_ok_and(|play| !play.world.in_game())
    }

    /// Leon alone becomes the game, where it stands.
    pub(crate) fn join_game(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut play) = self.play.try_borrow_mut()
            && !play.world.in_game()
        {
            let ground = play.ground.clone();
            play.world.join_game(&ground);
            self.alone.1 = true;
        }
        cx.notify();
    }

    /// The powers Leon alone always has, chosen again in Settings: taken
    /// at once when it is out (a dash running ends when the dash goes),
    /// kept for the next time a game began as Leon alone ends.
    pub(crate) fn set_alone_powers(&mut self, powers: Powers, cx: &mut Context<Self>) {
        if self.alone.0 == powers {
            return;
        }
        self.alone.0 = powers;
        if let Ok(mut play) = self.play.try_borrow_mut()
            && !play.world.in_game()
        {
            play.world.set_alone_powers(powers);
        }
        cx.notify();
    }

    /// Every key let go: a text box took the keyboard from Leon alone.
    pub(crate) fn release_all(&mut self) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            play.world.input.release_all();
        }
    }

    /// Where the square stands (window pixels, the middle of its feet);
    /// `None` in the air.
    pub(crate) fn feet(&self) -> Option<(f32, f32)> {
        self.play.try_borrow().ok()?.weight().at
    }

    /// The middle of the square (window pixels), on the ground or not.
    pub(crate) fn middle(&self) -> Option<(f32, f32)> {
        Some(self.play.try_borrow().ok()?.world.body.rect().centre())
    }

    /// Adds `pixels` to Leon alone's scroll (GAME-2).
    pub(crate) fn scroll(&mut self, pixels: f32) {
        if self.scroll.0 == 0. {
            self.scroll.1 = Instant::now();
        }
        self.scroll.0 += pixels;
    }

    /// Sends this frame's slice of Leon alone's scroll at its middle;
    /// whether some is left for the next frames.
    fn drain_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (left, last) = self.scroll;
        if left == 0. {
            return false;
        }
        let now = Instant::now();
        let slice = crate::leon_mouse::scroll_slice(left, now.duration_since(last).as_secs_f32());
        self.scroll = (left - slice, now);
        if let Some(middle) = self.middle()
            && slice != 0.
        {
            let at = crate::leon_mouse::scroll_target(middle, self.kept.main.get());
            window.defer(cx, move |window, cx| {
                crate::leon_mouse::scroll_by(at, slice, window, cx);
            });
        }
        true
    }

    /// Leon alone just clicked what it stands on (GAME-2).
    pub(crate) fn clicked(&mut self) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            play.world.clicked();
        }
    }

    /// Whether it is ending: its keys no longer go to it.
    pub(crate) fn quitting(&self) -> bool {
        self.play
            .try_borrow()
            .is_ok_and(|play| play.world.quitting.is_some())
    }

    /// How long reading the last frame and building its ground take,
    /// and how many pieces and solid rectangles they give: the preview's
    /// benchmark.
    #[cfg(feature = "preview")]
    pub(crate) fn time_ground(
        &self,
        window: &Window,
    ) -> Option<(Duration, Duration, usize, usize)> {
        let viewport = window.viewport_size();
        let size = (f32::from(viewport.width), f32::from(viewport.height));
        let mut play = self.play.try_borrow_mut().ok()?;
        Some(play.time_ground(window.rendered_scene(), window.scale_factor(), size))
    }

    /// The preview's game shot shows what a game in full swing looks
    /// like: two powers running, a score past 10, a timed flag.
    #[cfg(feature = "preview")]
    pub(crate) fn in_full_swing(&mut self) {
        if let Ok(mut play) = self.play.try_borrow_mut() {
            play.world.in_full_swing();
        }
    }

    /// The next frame in a moment, unless one is already coming.
    fn wake_later(&mut self, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        if self.wake.is_some() {
            return;
        }
        self.wake = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |game, cx| {
                game.wake = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Whether frames move the game on: while Leon is the active window.
    #[cfg_attr(
        not(feature = "preview"),
        expect(clippy::unused_self, reason = "the preview's window drives itself")
    )]
    fn live(&self, window: &Window) -> bool {
        #[cfg(feature = "preview")]
        if self.driven {
            return true;
        }
        window.is_window_active()
    }

    /// Reads the last frame and moves the game on; whether the next frame
    /// must come at once, and whether the game is over.
    fn advance(&mut self, window: &Window) -> Option<(bool, bool)> {
        let now = Instant::now();
        let seconds = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let active = self.live(window);
        let mut play = self.play.try_borrow_mut().ok()?;
        let ending = play.world.quitting.is_some();
        if active || ending {
            let viewport = window.viewport_size();
            let size = (f32::from(viewport.width), f32::from(viewport.height));
            let started = Instant::now();
            let mut shapes = self.kept.objects.borrow().clone();
            shapes.card = self.drawn.get();
            shapes.zoom = zoom(window);
            let read = play.read(
                window.rendered_scene(),
                window.scale_factor(),
                size,
                &shapes,
            );
            if read {
                tracing::trace!(us = started.elapsed().as_micros(), "game: ground built");
            }
            play.advance(seconds);
        } else {
            // Its keys' releases go elsewhere meanwhile.
            play.world.input.release_all();
        }
        self.kept
            .best
            .set(self.kept.best.get().max(play.world.score));
        let finished = play.world.finished();
        Some((ending || (active && play.busy()), finished))
    }

    /// Tells the workspace where the square stands when that changed.
    fn report(&mut self, cx: &mut Context<Self>) {
        let Ok(play) = self.play.try_borrow() else {
            return;
        };
        let weight = play.weight();
        if weight.at != self.weight || weight.landed > 0. {
            self.weight = weight.at;
            cx.emit(weight);
        }
    }
}

impl Render for Game {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let best = self.kept.best.get();
        let Some((busy, finished)) = self.advance(window) else {
            return div().into_any_element();
        };
        if self.kept.best.get() > best {
            cx.emit(Best(self.kept.best.get()));
        }
        if finished {
            cx.emit(Weight::NONE);
            cx.emit(Finished);
            return div().into_any_element();
        }
        self.report(cx);
        let scrolling = self.drain_scroll(window, cx);
        let hidden = self.play.try_borrow().is_ok_and(|play| play.hidden());
        match pace(
            busy || scrolling,
            self.is_alone(),
            self.live(window) && !hidden,
        ) {
            Pace::Now => window.request_animation_frame(),
            Pace::After(wait) => self.wake_later(wait, window, cx),
            Pace::Still => {}
        }
        let play = Rc::clone(&self.play);
        // Leon alone: no card, nor its block in the ground.
        let card = if self.is_alone() {
            self.drawn.set(None);
            None
        } else {
            Some(self.card_view(window, cx))
        };
        let drag = self.drag_listener(cx);
        #[cfg(feature = "preview")]
        let show_ground = self.show_ground;
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                canvas(
                    {
                        let play = Rc::clone(&play);
                        move |_, window, cx| {
                            let Ok(mut play) = play.try_borrow_mut() else {
                                return Vec::new();
                            };
                            hud::words(&mut play, window, cx)
                        }
                    },
                    move |_, mut texts, window, cx| {
                        if let Ok(play) = play.try_borrow() {
                            #[cfg(feature = "preview")]
                            if show_ground {
                                paint::ground(&play, window);
                            }
                            paint::paint(&play, window);
                        }
                        for text in &mut texts {
                            text.paint(window, cx);
                        }
                    },
                )
                .size_full(),
            )
            .children(card)
            .children(drag)
            .into_any_element()
    }
}

/// `bounds` as a rectangle in logical pixels.
fn rect_of(bounds: Bounds<Pixels>) -> Rect {
    Rect::new(
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
}

#[cfg(test)]
mod tests {
    use super::{IDLE, IDLE_ALONE, Pace, pace};

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn joining_and_leaving_a_game_keeps_the_companion_and_its_latest_powers(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::workspace_tests::{one_flow, workspace};
        use leon_domain::CompanionPower;

        let mut snapshot = one_flow();
        snapshot.settings.companion_powers.clear();
        let (view, core, cx) = workspace(cx, snapshot.clone());
        let game = cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.toggle_companion(window, cx);
                let game = w.game.clone().unwrap();
                assert!(game.read(cx).is_alone());
                w.toggle_game(window, cx);
                w.toggle_companion(window, cx);
                assert!(!game.read(cx).is_alone());
                assert!(!game.read(cx).quitting());
                game
            })
        });
        snapshot.settings.companion_powers = vec![CompanionPower::Dash];
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.toggle_game(window, cx);
                assert_eq!(w.game.as_ref(), Some(&game));
                assert!(game.read(cx).is_alone());
                assert!(game.read(cx).play.borrow().world.companion.unwrap().dash);
                w.toggle_companion(window, cx);
                assert!(game.read(cx).quitting());
            });
        });
    }

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn game_keys_release_and_finished_games_stop_reporting_scores(cx: &mut gpui::TestAppContext) {
        use crate::workspace_tests::{one_flow, workspace};
        use gpui::{Keystroke, Modifiers};
        use leon_core::Intent;

        let (view, mut core, cx) = workspace(cx, one_flow());
        let game = cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.toggle_game(window, cx);
                let game = w.game.clone().unwrap();
                let held = |cx: &gpui::App| game.read(cx).play.borrow().world.input.any();
                w.game_modifiers(
                    Modifiers {
                        shift: true,
                        ..Modifiers::default()
                    },
                    window,
                    cx,
                );
                assert!(held(cx));
                w.game_modifiers(Modifiers::default(), window, cx);
                assert!(!held(cx));
                game.update(cx, |g, cx| g.press(super::Key::Left, cx));
                assert!(held(cx));
                w.game_key_up(
                    &Keystroke::parse_with_os("shift-a", cx.platform_info().os).unwrap(),
                    cx,
                );
                assert!(!held(cx));
                game.update(cx, |_, cx| cx.emit(super::Best(7)));
                w.end_game(cx);
                assert!(game.read(cx).quitting());
                game
            })
        });
        assert_eq!(core.intents.try_recv().unwrap().1, Intent::GameBest(7));
        game.update(cx, |_, cx| cx.emit(super::Finished));
        assert!(view.read_with(cx, |w, _| w.game.is_none()));
        game.update(cx, |_, cx| cx.emit(super::Best(8)));
        assert!(core.intents.try_recv().is_err());
    }

    #[test]
    fn frames_come_at_once_while_moving_slower_at_rest_and_never_when_unseen() {
        // (busy, alone, active, hidden, pace)
        let cases = [
            (true, true, true, false, Pace::Now),
            (true, false, true, false, Pace::Now),
            (false, true, true, false, Pace::After(IDLE_ALONE)),
            (false, false, true, false, Pace::After(IDLE)),
            (false, true, false, false, Pace::Still),
            (false, false, false, false, Pace::Still),
            (false, true, true, true, Pace::Still),
        ];
        for (busy, alone, active, hidden, expected) in cases {
            assert_eq!(
                pace(busy, alone, active && !hidden),
                expected,
                "busy {busy}, alone {alone}, active {active}, hidden {hidden}"
            );
        }
        assert!(IDLE_ALONE.as_secs_f32() >= 1. / 30., "25 a second at most");
    }
}
