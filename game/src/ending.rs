//! The two endings of the tower, by the ticks since its last fight's picture went.
/// What an ending shows. Places are in the disc's dots.
#[derive(Debug, PartialEq)]
pub enum Show {
    Nothing,
    /// A page of the story.
    Story(usize),
    /// The credits over the picture, which has moved by this many dots: each line and its height.
    Credits(f32, Vec<(usize, f32)>),
    Noise,
    Card,
}
struct Times {
    /// Each page's start.
    pages: [u32; 3],
    /// The story's end, then the picture's start and the credits' end.
    told: u32,
    scene: u32,
    done: u32,
    /// The first line's height when the picture starts, the lines' distance, and the last line's height then and when
    /// it stops.
    lines: [f32; 4],
}
/// Of the boss of the tower, then of the one behind it.
const TIMES: [Times; 2] = [
    Times { pages: [123, 573, 1121], told: 1636, scene: 1747, done: 9979, lines: [280., 128.64, 2140., 113.] },
    Times { pages: [134, 646, 1066], told: 1384, scene: 1500, done: 8286, lines: [279.5, 96.54, 1774.5, 109.] },
];
/// The ticks of a fade, and of the picture's.
const FADE: u32 = 84;
const DAWN: u32 = 61;
const NOISE: u32 = 96;
const CARD: u32 = NOISE + 33;
const DARK: u32 = CARD + 300;
/// When the music starts after the first page.
const MUSIC: u32 = 34;
pub const LINES: std::ops::RangeInclusive<usize> = 8..=22;

/// The picture and how much light is taken off it, 0 to 1.
pub fn show(ending: usize, t: u32) -> (Show, f32) {
    let w = &TIMES[ending];
    let rise = |from: u32, over: u32| (t.saturating_sub(from) as f32 / over as f32).min(1.);
    if t < w.pages[0] {
        (Show::Nothing, 1.)
    } else if t < w.told + FADE {
        let page = w.pages.iter().filter(|&&p| t >= p).count() - 1;
        (Show::Story(page), (1. - rise(w.pages[0], FADE)).max(rise(w.told, FADE)))
    } else if t < w.scene {
        (Show::Nothing, 1.)
    } else if t < w.done + FADE {
        let [first, step, last, stop] = w.lines;
        let run = (t - w.scene) as f32;
        let up = run * 0.25;
        let place = |n: usize| {
            if n == *LINES.end() { (last - up).max(stop) } else { first + step * (n - LINES.start()) as f32 - up }
        };
        let lines = LINES.map(|n| (n, place(n))).filter(|l| (-32. ..240.).contains(&l.1)).collect();
        // The second picture passes by.
        let by = if ending == 1 { (run * 0.078).min(512.) } else { 0. };
        (Show::Credits(by, lines), (1. - rise(w.scene, DAWN)).max(rise(w.done, FADE)))
    } else if (w.done + NOISE..w.done + CARD).contains(&t) {
        (Show::Noise, 0.)
    } else if (w.done + CARD..w.done + DARK + FADE).contains(&t) {
        (Show::Card, rise(w.done + DARK, FADE))
    } else {
        (Show::Nothing, 1.)
    }
}
/// When the first page comes, when the music starts, and when all is over.
pub fn span(ending: usize) -> [u32; 3] {
    let w = &TIMES[ending];
    [w.pages[0], w.pages[0] + MUSIC, w.done + DARK + FADE]
}
/// How far the face is in each of its six shapes: it takes them in turn, each quickly, and lets go slowly.
pub fn shapes(t: u32) -> [f32; 6] {
    const PEAKS: [f32; 6] = [1., 0.75, 1., 0.5, 0., 0.06];
    std::array::from_fn(|n| {
        let t = (t + 64 - 8 * n as u32) % 48;
        PEAKS[n] * if t < 8 { t as f32 / 8. } else { (1. - (t - 8) as f32 / 28.).max(0.) }
    })
}

#[cfg(test)]
#[test]
fn an_ending_shows_all_in_turn() {
    for (n, times) in TIMES.iter().enumerate() {
        let mut seen = vec![];
        for t in 0..span(n)[2] {
            let (show, dark) = show(n, t);
            assert!((0. ..=1.).contains(&dark));
            let kind = match show {
                Show::Nothing => continue,
                Show::Story(page) => page,
                Show::Credits(..) => 3,
                Show::Noise => 4,
                Show::Card => 5,
            };
            if seen.last() != Some(&kind) {
                seen.push(kind);
            }
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5]);
        // The last line stays on the screen when the others are gone.
        let (Show::Credits(_, lines), _) = show(n, times.done) else { panic!("no credits") };
        assert_eq!(lines, [(*LINES.end(), times.lines[3])]);
    }
}
