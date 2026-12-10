//! The game's power effects (GAME-1): each power's sparks go their way
//! and age in its colours, a power's move bursts in them, and none show
//! with reduced motion.
//!
//! Movement and scoring give their feedback on the game's clock.

use super::fx::{Emitter, Fx, Ghost, Tint, Word};
use super::rect::Rect;
use super::world::{Event, Power};

/// The sparks' ages and places at `at` seconds into 0.1 s of `spark`
/// from a square in (50, 50) facing right.
fn sparks(power: Power, still: bool, at: f32) -> Vec<(u8, (f32, f32))> {
    let mut fx = Fx::new(still, 7);
    let from = Emitter {
        power,
        middle: (50., 50.),
        half: 5.5,
        facing: 1.,
    };
    for frame in 0_u8..6 {
        fx.trail(f32::from(frame) / 60., None, None, Some(from));
    }
    fx.dots(at)
        .filter_map(|d| match d.tint {
            Tint::Spark(p, age) if p == power => Some((age, d.at)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_power_sparks_from_its_side_ageing_and_not_with_reduced_motion() {
    // Which way each power's sparks went from the middle (below,
    // behind, above), and a moment they have all aged.
    type Way = fn((f32, f32)) -> bool;
    let went: [(Power, Way, f32); 4] = [
        (Power::Jet, |(_, y)| y > 55., 0.2),
        (Power::Dash, |(x, _)| x < 45., 0.17),
        (Power::Glide, |(_, y)| y < 51., 0.33),
        (Power::Wall, |(x, y)| x < 56. && y < 56., 0.25),
    ];
    for (power, way, late) in went {
        let young = sparks(power, false, 0.09);
        assert!(young.len() >= 10, "{power:?}: {young:?}");
        assert!(young.iter().any(|(age, _)| *age == 0), "{power:?}");
        assert!(young.iter().all(|(_, at)| way(*at)), "{power:?}: {young:?}");
        let old = sparks(power, false, late);
        assert!(!old.is_empty(), "{power:?}");
        assert!(old.iter().all(|(age, _)| *age > 0), "{power:?}: {old:?}");
        assert_eq!(sparks(power, true, 0.09), Vec::new(), "{power:?}");
    }
}

#[test]
fn a_power_move_bursts_in_its_colour() {
    let at = (50., 50.);
    let cases = [
        (Event::Jumped { at, high: true }, Some(Power::High)),
        (Event::Jumped { at, high: false }, None),
        (Event::Doubled { at }, Some(Power::Double)),
        (Event::Kicked { at, side: 1. }, Some(Power::Wall)),
    ];
    for (event, burst) in cases {
        let mut fx = Fx::new(false, 3);
        fx.react(&[event], 0., at);
        let powers: Vec<Power> = fx
            .dots(0.05)
            .filter_map(|d| match d.tint {
                Tint::Spark(power, _) => Some(power),
                _ => None,
            })
            .collect();
        match burst {
            Some(power) => {
                assert!(powers.len() >= 8, "{event:?}: {powers:?}");
                assert!(powers.iter().all(|p| *p == power), "{event:?}: {powers:?}");
            }
            None => assert_eq!(powers, Vec::new(), "{event:?}"),
        }
    }
}

#[test]
fn scoring_and_collecting_powers_still_give_feedback_with_reduced_motion() {
    let goal = Rect::square(90., 40., 12.);
    let power = Power::Glide;
    let square = (12., 18.);
    let events = [
        Event::Reached { goal },
        Event::Timed,
        Event::Picked { power, at: goal },
    ];
    for still in [true, false] {
        let mut fx = Fx::new(still, 7);
        fx.react(&events, 1., square);
        assert_eq!(fx.absorbed, Some((goal, power, 1.)));
        assert!(fx.flash_until > 1.);
        let confetti: Vec<_> = fx.dots(1.1).collect();
        assert_eq!(confetti.is_empty(), still);
        assert!(
            confetti
                .iter()
                .all(|d| matches!(d.tint, Tint::Confetti(_)) && d.at != goal.centre())
        );
        let rings: Vec<_> = fx.rings(1.1).collect();
        assert_eq!(rings.len(), 2);
        assert_eq!((rings[0].0, rings[0].3), (goal.centre(), Tint::Goal));
        assert_eq!((rings[1].0, rings[1].3), (square, Tint::Power(power)));
        let (_, radius, opacity, _) = fx.rings(1.2).next().unwrap();
        assert!(radius > rings[0].1 && opacity < rings[0].2);
        let words = |t| fx.words(t).map(|(_, _, word)| word).collect::<Vec<_>>();
        assert_eq!(words(1.5), [Word::PlusOne, Word::Timed, Word::Power(power)]);
        assert_eq!(words(2.1), [Word::Timed]);
        assert!(fx.alive(2.1));
        assert!(!fx.alive(3.3));
    }
}

#[test]
fn movement_dust_fades_and_soft_landings_stay_quiet() {
    let at = (32., 75.);
    let mut fx = Fx::new(false, 42);
    fx.react(&[Event::Landed { at, impact: 0.01 }], 0., at);
    assert!(!fx.alive(0.));
    for event in [
        Event::Spawned { at },
        Event::Jumped { at, high: false },
        Event::Turned { at },
        Event::Kicked { at, side: -1. },
        Event::Dropped { at },
        Event::Landed { at, impact: 0.8 },
        Event::Expired {
            goal: Rect::square(10., 30., 12.),
        },
        Event::Ended { power: Power::Dash },
    ] {
        let mut fx = Fx::new(false, 17);
        fx.react(&[event], 1., at);
        let first = fx.dots(1.).next().unwrap();
        let later = fx.dots(1.2).next().unwrap();
        assert_eq!(first.tint, Tint::Dust);
        assert!(later.at.1 < first.at.1);
        assert!(later.size.0 < first.size.0 && later.alpha < first.alpha);
        assert!(!fx.alive(1.5));
    }
    fx.react(&[Event::Doubled { at }], 2., at);
    assert_eq!(fx.rings(2.).next().unwrap().0, at);
    assert!(fx.dots(2.).all(|d| d.tint != Tint::Dust));
}

#[test]
fn a_trail_throttles_repeated_frames_and_expires_without_new_input() {
    for still in [true, false] {
        let mut fx = Fx::new(still, 2);
        for born in [0., 0.001, 0.05] {
            let ghost = Ghost {
                born,
                ..Ghost::default()
            };
            fx.trail(born, Some(ghost), Some((20., 10.)), None);
        }
        assert_eq!(fx.ghosts(0.06).count(), if still { 0 } else { 2 });
        assert_eq!(fx.dots(0.06).count(), usize::from(!still));
        assert_eq!(fx.ghosts(0.16).count(), usize::from(!still));
        assert!(!fx.alive(0.6));
    }
}
