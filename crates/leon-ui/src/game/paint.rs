//! How the game looks (GAME-1): the square (the loader's square, turned and
//! squashed), its afterimages, dust and confetti, rings, the destination's
//! flag and the power-ups' marks. Painted in logical pixels where they
//! are; nothing shows the ground. All of it is paths, which the ground
//! never reads (`scene`): what the game draws is never ground.

use gpui::{PathBuilder, Pixels, Point, Rgba, Window, point, px};

use super::fx::{ABSORB, Tint, back_out, ease_out};
use super::play::{POP_TIME, Play};
use super::pose::{EYES, Shape};
use super::rect::Rect;
use super::tuning::SIDE;
use super::world::{ITEM, NEXT_GOAL, Pickup, Power};
use crate::spinner::{fill_outline, square_outline};
use crate::theme;

/// The square's corners' radius, as a share of its side.
const RADIUS: f32 = 2. / SIDE;
/// How long a power's last seconds blink, and how fast.
const BLINK: (f32, f32) = (3., 4.);
/// A floating flag hovers this far up and down, once every this many
/// seconds.
const HOVER: (f32, f32) = (2., 1.6);
/// A new flag's pulses: how many, one every this, each growing over this.
const CALL: (u8, f32, f32) = (5, 0.4, 0.6);
/// How long they last.
const CALL_TIME: f32 = 2.2;
/// The hint pointing to a new flag: how long it shows, how far from the
/// square's middle, how near the flag it fades out.
pub(super) const HINT: (f32, f32, f32) = (4., 20., 120.);

/// An arrow by the square pointing to a new flag, while it is far: fading
/// in, out after `HINT`'s time, and as the square gets near.
fn hint(play: &Play, window: &mut Window) {
    let world = &play.world;
    let t = world.clock - world.goal_since;
    let (_, out, _) = HINT;
    if world.quitting.is_some() {
        return;
    }
    let (x, y) = world.drawn_at();
    let (sx, sy) = (x + SIDE / 2., y + SIDE / 2.);
    let (gx, gy) = world.goal.centre();
    let (dx, dy) = (gx - sx, gy - sy);
    let d = dx.hypot(dy);
    let alpha = hint_alpha(t, d);
    if alpha <= 0. {
        return;
    }
    let (ux, uy) = (dx / d, dy / d);
    let tip = (sx + ux * (out + 6.), sy + uy * (out + 6.));
    let back = (sx + ux * out, sy + uy * out);
    let side = (-uy * 4., ux * 4.);
    triangle(
        [
            pt(tip),
            pt((back.0 + side.0, back.1 + side.1)),
            pt((back.0 - side.0, back.1 - side.1)),
        ],
        faded(theme::ok(), alpha),
        window,
    );
}

/// How much the hint shows `t` seconds after its flag appeared, the
/// square `d` away: fading in over 0.2 s, out over its last 0.8 s, and
/// out as the square gets within 80 px of `HINT`'s nearness.
pub(super) fn hint_alpha(t: f32, d: f32) -> f32 {
    let (time, _, near) = HINT;
    if !(0. ..time).contains(&t) {
        return 0.;
    }
    (t / 0.2).min(1.) * ((time - t) / 0.8).min(1.) * ((d - near) / 80.).clamp(0., 1.)
}

/// A timed flag's ring's radius.
const TIMER_RADIUS: f32 = 11.;
/// The beacon over the destination: one every this, growing over its
/// life.
const BEACON: (f32, f32) = (1.5, 0.9);

/// The colour of a power: its marks, its ring, its outline.
pub(crate) fn power_colour(power: Power) -> Rgba {
    match power {
        Power::High => theme::agent_color(3),
        Power::Double => theme::agent_color(1),
        Power::Glide => theme::agent_color(2),
        Power::Dash => theme::agent_color(6),
        Power::Wall => theme::agent_color(4),
    }
}

fn tint(tint: Tint) -> Rgba {
    match tint {
        Tint::Dust => theme::fg_muted(),
        Tint::Goal => theme::ok(),
        Tint::Power(power) => power_colour(power),
        Tint::Confetti(k) => match k % 4 {
            0 => theme::accent(),
            1 => theme::ok(),
            2 => theme::warn(),
            _ => theme::merged(),
        },
    }
}

fn faded(colour: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: colour.a * alpha.clamp(0., 1.),
        ..colour
    }
}

fn pt((x, y): (f32, f32)) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Paints the game's pieces, the square last.
pub(super) fn paint(play: &Play, window: &mut Window) {
    let world = &play.world;
    let now = world.clock;
    // Leon alone: no flag, no hint, no power-up.
    if world.in_game() {
        goal(play, window);
        hint(play, window);
        for pickup in &world.pickups {
            mark(pickup, now, window);
        }
    }
    if let Some((at, power, since)) = play.fx.absorbed {
        let u = (now - since) / ABSORB;
        if u < 1. {
            let (sx, sy) = world.body.rect().centre();
            let (mx, my) = at.centre();
            let middle = (mx + (sx - mx) * u, my + (sy - my) * u);
            let side = ITEM * (1. - u);
            let shrunk = Rect::square(middle.0 - side / 2., middle.1 - side / 2., side);
            draw_mark(power, shrunk, window);
        }
    }
    for (centre, radius, alpha, which) in play.fx.rings(now) {
        ring(centre, radius, 1.5, faded(tint(which), alpha), window);
    }
    for (ghost, alpha) in play.fx.ghosts(now) {
        square(
            ghost.at,
            SIDE,
            ghost.shape,
            faded(theme::accent(), alpha),
            window,
        );
    }
    for dot in play.fx.dots(now) {
        let colour = faded(tint(dot.tint), dot.alpha);
        let (sin, cos) = dot.turn.sin_cos();
        let (w, h) = dot.size;
        let outline = square_outline([0.25; 4], |(x, y)| {
            let (x, y) = (x * w, y * h);
            (x * cos - y * sin, x * sin + y * cos)
        });
        fill_outline(
            &outline,
            |(x, y)| pt((dot.at.0 + x, dot.at.1 + y)),
            colour,
            window,
        );
    }
    let drawn = world.drawn_at();
    let shape = play.shape();
    if let Some((power, left)) = world.active().max_by(|a, b| a.1.total_cmp(&b.1))
        && (left > BLINK.0 || (left * BLINK.1).fract() < 0.5)
    {
        let grown = (drawn.0 - 1.5, drawn.1 - 1.5);
        square(grown, SIDE + 3., shape, power_colour(power), window);
    }
    let colour = if now < play.fx.flash_until {
        theme::fg()
    } else {
        theme::accent()
    };
    square(drawn, SIDE, shape, colour, window);
    eyes(drawn, shape, window);
}

/// The square of `side` whose top left at rest is `top_left`, shaped by
/// `shape` round the middle of its bottom.
fn square(top_left: (f32, f32), side: f32, shape: Shape, colour: Rgba, window: &mut Window) {
    let place = placed(top_left, side, shape);
    let outline = square_outline([RADIUS; 4], place);
    fill_outline(&outline, |(x, y)| pt((x, y)), colour, window);
}

/// Where a point of the square of `side` at `top_left`, in its own units
/// (side 1 round its middle), is drawn once shaped: scaled, turned round
/// the middle of its bottom, moved by its drift.
fn placed(top_left: (f32, f32), side: f32, shape: Shape) -> impl Fn((f32, f32)) -> (f32, f32) {
    let pivot = (
        top_left.0 + side / 2. + shape.drift,
        top_left.1 + side - shape.lift * side,
    );
    let (w, h) = (side * shape.sx * shape.scale, side * shape.sy * shape.scale);
    let (sin, cos) = shape.turn.to_radians().sin_cos();
    move |(x, y)| {
        let (x, y) = (x * w, (y - 0.5) * h);
        (pivot.0 + x * cos - y * sin, pivot.1 + x * sin + y * cos)
    }
}

/// The square's eyes, looking where it goes, blinking.
fn eyes(top_left: (f32, f32), shape: Shape, window: &mut Window) {
    let place = placed(top_left, SIDE, shape);
    let (w, h, apart, up) = EYES;
    let h = h * shape.open;
    for side in [-1., 1.] {
        let (cx, cy) = (
            side * apart + shape.look.0 / SIDE,
            -up + shape.look.1 / SIDE,
        );
        let outline = square_outline([0.5; 4], |(x, y)| place((cx + x * w, cy + y * h)));
        fill_outline(&outline, |(x, y)| pt((x, y)), theme::window(), window);
    }
}

/// The destination: its flag popping in, waving, with a beacon; the one
/// just reached swelling then gone.
fn goal(play: &Play, window: &mut Window) {
    let world = &play.world;
    let now = world.clock;
    if let Some((old, since)) = world.reached_goal {
        let t = now - since;
        if t < NEXT_GOAL {
            // One spring, 5 Hz, damping 0.4: from 1.35 back to 1.
            let omega = std::f32::consts::TAU * 5.;
            let swell = 0.35 * (-0.4 * omega * t).exp() * (omega * 0.917 * t).cos();
            flag(old, 1. + swell, now, window);
        }
    }
    let t = now - world.goal_since;
    if t < 0. {
        return;
    }
    // Floating: a slow hover.
    let goal = if play.ground.support(&world.goal).is_none() {
        world
            .goal
            .shifted(0., HOVER.0 * (std::f32::consts::TAU * now / HOVER.1).sin())
    } else {
        world.goal
    };
    flag(goal, back_out(t / POP_TIME), now, window);
    if let Some((left, total)) = world.goal_time {
        let colour = super::hud::time_colour(left);
        arc(
            goal.centre(),
            TIMER_RADIUS,
            left / total,
            (colour, 2.5),
            window,
        );
    }
    // New or moved: pulses calling the eye for a while.
    let (cx, cy) = goal.centre();
    for k in 0..CALL.0 {
        let u = (t - f32::from(k) * CALL.1) / CALL.2;
        if (0. ..1.).contains(&u) {
            let radius = 6. + 24. * ease_out(u);
            ring(
                (cx, cy),
                radius,
                1.5,
                faded(theme::ok(), 0.6 * (1. - u)),
                window,
            );
        }
    }
    let u = (now % BEACON.0) / BEACON.1;
    if u < 1. && t > CALL_TIME {
        let (cx, cy) = goal.centre();
        let radius = 4. + 16. * ease_out(u);
        ring(
            (cx, cy),
            radius,
            1.,
            faded(theme::ok(), 0.3 * (1. - u)),
            window,
        );
    }
}

/// A pole and its pennant, standing on `at`'s bottom, scaled round it.
pub(super) fn flag(item: Rect, scale: f32, now: f32, window: &mut Window) {
    let base = (item.x + 2.75, item.bottom());
    let place =
        |(x, y): (f32, f32)| pt((base.0 + (x - 2.75) * scale, base.1 + (y - item.h) * scale));
    let pole = Rect::new(
        base.0 - 0.75 * scale,
        base.1 - item.h * scale,
        1.5 * scale,
        item.h * scale,
    );
    fill_rect(pole, theme::fg_muted(), window);
    let wave = 1.5 * (std::f32::consts::TAU * 2. * now).sin();
    triangle(
        [
            place((3.5, 0.)),
            place((item.w, 3.5 + wave)),
            place((3.5, 7.)),
        ],
        theme::ok(),
        window,
    );
}

/// A power-up lying there: bobbing, three dots going round it.
fn mark(pickup: &Pickup, now: f32, window: &mut Window) {
    let tau = std::f32::consts::TAU;
    let bob = 2. * (tau * now / 1.33).sin();
    let at = pickup.at.shifted(0., bob);
    draw_mark(pickup.power, at, window);
    let (cx, cy) = at.centre();
    let colour = faded(power_colour(pickup.power), 0.8);
    for k in 0..3_u8 {
        let angle = tau * (now / 1.5 + f32::from(k) / 3.);
        let dot = Rect::square(cx + 9. * angle.cos() - 1., cy + 9. * angle.sin() - 1., 2.);
        fill_rect(dot, colour, window);
    }
}

/// A power's mark in `at`: one chevron up for the higher jump, two for
/// the double jump, a wing (a flat bar) for the glide.
pub(super) fn draw_mark(power: Power, at: Rect, window: &mut Window) {
    let Rect { x, y, w, h } = at;
    let colour = power_colour(power);
    let up = |top: f32, bottom: f32| {
        [
            point(px(x + w * 0.08), px(bottom)),
            point(px(x + w / 2.), px(top)),
            point(px(x + w * 0.92), px(bottom)),
        ]
    };
    match power {
        Power::High => triangle(up(y + h * 0.17, y + h * 0.83), colour, window),
        Power::Double => {
            triangle(up(y, y + h / 2.), colour, window);
            triangle(up(y + h / 2., y + h), colour, window);
        }
        Power::Glide => {
            let wing = Rect::new(x, y + h / 2. - h / 6., w, h / 3.);
            fill_rect(wing, colour, window);
        }
        // An arrow head pointing right, a dash behind it.
        Power::Dash => {
            let right = [
                point(px(x + w * 0.4), px(y + h * 0.1)),
                point(px(x + w), px(y + h / 2.)),
                point(px(x + w * 0.4), px(y + h * 0.9)),
            ];
            triangle(right, colour, window);
            fill_rect(Rect::new(x, y + h * 0.4, w * 0.35, h * 0.2), colour, window);
        }
        // A wall and a chevron going up off it.
        Power::Wall => {
            fill_rect(Rect::new(x, y, w * 0.25, h), colour, window);
            let up_right = [
                point(px(x + w * 0.4), px(y + h * 0.85)),
                point(px(x + w * 0.7), px(y + h * 0.15)),
                point(px(x + w), px(y + h * 0.85)),
            ];
            triangle(up_right, colour, window);
        }
    }
}

fn triangle(corners: [Point<Pixels>; 3], colour: Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.move_to(corners[0]);
    path.line_to(corners[1]);
    path.line_to(corners[2]);
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// A filled rectangle.
fn fill_rect(r: Rect, colour: Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.move_to(pt((r.x, r.y)));
    path.line_to(pt((r.right(), r.y)));
    path.line_to(pt((r.right(), r.bottom())));
    path.line_to(pt((r.x, r.bottom())));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// A timed flag's ring: the share `full` of a circle 2.5 thick from its
/// top, clockwise, emptying as the time runs out.
/// A timer's ring: its track in `surface_2`, then the share `full` left
/// in `colour`, both 3 thick: the game card's.
pub(super) fn timer_ring(
    centre: (f32, f32),
    radius: f32,
    full: f32,
    colour: Rgba,
    window: &mut Window,
) {
    ring(centre, radius, 3., theme::surface_2(), window);
    arc(centre, radius, full, (colour, 3.), window);
}

fn arc(
    centre: (f32, f32),
    radius: f32,
    full: f32,
    (colour, width): (Rgba, f32),
    window: &mut Window,
) {
    let full = full.clamp(0., 1.);
    if full <= 0. {
        return;
    }
    let mut path = PathBuilder::stroke(px(width));
    let at = |share: f32| {
        let angle = std::f32::consts::TAU * share - std::f32::consts::FRAC_PI_2;
        pt((
            centre.0 + radius * angle.cos(),
            centre.1 + radius * angle.sin(),
        ))
    };
    path.move_to(at(0.));
    for k in 1..=48_u8 {
        path.line_to(at(full * f32::from(k) / 48.));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// A circle's outline, `width` thick.
fn ring(centre: (f32, f32), radius: f32, width: f32, colour: Rgba, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(width));
    let radii = point(px(radius), px(radius));
    let (left, right) = (
        pt((centre.0 - radius, centre.1)),
        pt((centre.0 + radius, centre.1)),
    );
    path.move_to(left);
    path.arc_to(radii, px(0.), false, true, right);
    path.arc_to(radii, px(0.), false, true, left);
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// The ground as the game reads it, outlined over the window: for the
/// preview's debug shot only, never in the app.
#[cfg(feature = "preview")]
pub(super) fn ground(play: &Play, window: &mut Window) {
    for r in play.ground.solids() {
        fill_rect(*r, faded(theme::err(), 0.45), window);
    }
}

#[cfg(test)]
mod tests {
    use super::hint_alpha;

    #[test]
    fn a_tilted_square_stays_above_its_support_as_it_changes_shape() {
        use super::{Shape, placed};
        for turn in [0., 45., 90., 180., 315.] {
            let mut shape = Shape {
                turn,
                sx: 1.25,
                sy: 0.8,
                drift: 2.,
                ..Shape::default()
            };
            shape.lift = shape.reach_below();
            let place = placed((10., 20.), 12., shape);
            let bottom = [(-0.5, -0.5), (-0.5, 0.5), (0.5, -0.5), (0.5, 0.5)]
                .map(|p| place(p).1)
                .into_iter()
                .fold(f32::MIN, f32::max);
            assert!((bottom - 32.).abs() < 1e-4, "{turn} degrees");
        }
    }

    #[test]
    fn power_effects_match_their_marks_and_fading_preserves_the_hue() {
        use super::{Power, Tint, faded, power_colour, tint};
        let mut colors = Vec::new();
        for power in Power::ALL {
            let color = power_colour(power);
            assert!(!colors.contains(&color));
            colors.push(color);
            assert_eq!(tint(Tint::Power(power)), color);
            assert_eq!(faded(color, 1.2), color);
            assert_eq!(faded(color, -0.2), gpui::Rgba { a: 0., ..color });
        }
        for i in 0..4 {
            assert_eq!(tint(Tint::Confetti(i)), tint(Tint::Confetti(i + 4)));
        }
        assert_ne!(tint(Tint::Goal), tint(Tint::Dust));
    }

    /// The arrow to a new flag shows while it is new and far, and fades.
    #[test]
    fn the_hint_to_a_new_flag_shows_while_it_is_new_and_far() {
        // (seconds since it appeared, how far, how much it shows)
        let cases = [
            (-0.1, 500., 0.),
            (0.1, 500., 0.5),
            (1., 500., 1.),
            (3.6, 500., 0.5),
            (4.1, 500., 0.),
            (1., 160., 0.5),
            (1., 100., 0.),
        ];
        for (t, d, alpha) in cases {
            assert!(
                (hint_alpha(t, d) - alpha).abs() < 1e-3,
                "{t} s, {d} px: {}",
                hint_alpha(t, d)
            );
        }
    }
}
