//! Feedback for movement and scoring, on the game's clock (GAME-1).

use super::fx::{Fx, Ghost, Tint, Word};
use super::rect::Rect;
use super::world::{Event, Power};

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
        Event::Jumped { at },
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
    assert_eq!(fx.dots(2.).count(), 0);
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
            fx.trail(born, Some(ghost), Some((20., 10.)));
        }
        assert_eq!(fx.ghosts(0.06).count(), if still { 0 } else { 2 });
        assert_eq!(fx.dots(0.06).count(), usize::from(!still));
        assert_eq!(fx.ghosts(0.16).count(), usize::from(!still));
        assert!(!fx.alive(0.6));
    }
}
