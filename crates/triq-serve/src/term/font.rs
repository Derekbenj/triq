//! The page's letters, read out of its font. Press Start 2P draws every letter of squares, on
//! a grid of eight by eight, and the terminal draws its headings and its name of the same
//! squares: it reads each letter's outline from the font the page is served, which is in the
//! program, and fills it square by square.
//!
//! Of the font's file only what that takes is read: which shape a letter has (`cmap`, in the
//! form that lists stretches of letters), where a shape is (`loca`), and its outline (`glyf`),
//! which in this font is rings of corners with straight edges between them.

const FONT: &[u8] = include_bytes!("../../assets/press-start-2p.ttf");

/// How many of the font's squares a letter's room is wide and high.
pub const ROOM: usize = 8;

/// A whole number of two bytes, or of four, at a place in the font's file.
fn two(at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(FONT.get(at..at + 2)?.try_into().ok()?)))
}

fn four(at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(FONT.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Where a table of the font begins.
fn table(name: &[u8; 4]) -> Option<usize> {
    let listed = (0..two(4)?).map(|table| 12 + 16 * table);
    listed.into_iter().find(|at| FONT.get(*at..*at + 4) == Some(name)).and_then(|at| four(at + 8))
}

/// Which of the font's shapes a letter has.
fn shape(letter: char) -> Option<usize> {
    let (letters, code) = (table(b"cmap")?, letter as usize);
    for listed in 0..two(letters + 2)? {
        let list = letters + four(letters + 8 + 8 * listed)?;
        if two(list)? != 4 {
            continue;
        }
        // Stretches of letters: where each ends and begins, what is added to a letter of it to
        // have its shape, and for some a list to look the shape up in.
        let stretches = two(list + 6)? / 2;
        let (ends, begins) = (list + 14, list + 16 + 2 * stretches);
        let (added, looked_up) = (begins + 2 * stretches, begins + 4 * stretches);
        for stretch in (0..stretches).map(|stretch| 2 * stretch) {
            let (begin, end) = (two(begins + stretch)?, two(ends + stretch)?);
            if (begin..=end).contains(&code) {
                let shape = match two(looked_up + stretch)? {
                    0 => code,
                    far => two(looked_up + stretch + far + 2 * (code - begin)).filter(|shape| *shape != 0)?,
                };
                // The first shape of a font is the one for letters it does not have.
                return Some((shape + two(added + stretch)?) & 0xffff).filter(|shape| *shape != 0);
            }
        }
    }
    None
}

/// The outline of a shape: rings of corners, in the font's own measure, which is upwards.
fn outline(shape: usize) -> Option<Vec<Vec<(f64, f64)>>> {
    let (head, places, shapes) = (table(b"head")?, table(b"loca")?, table(b"glyf")?);
    let place = |shape: usize| match two(head + 50)? {
        0 => Some(2 * two(places + 2 * shape)?),
        _ => four(places + 4 * shape),
    };
    let (mut at, end) = (shapes + place(shape)?, shapes + place(shape + 1)?);
    if at == end {
        return Some(Vec::new());
    }
    // How many rings, and the last corner of each. A shape made of other shapes says a
    // number below nothing here, which reads as a great many: this font has none such.
    let rings = two(at).filter(|rings| *rings < 0x8000)?;
    let last: Vec<usize> = (0..rings).map(|ring| two(at + 10 + 2 * ring)).collect::<Option<_>>()?;
    at += 10 + 2 * rings;
    at += 2 + two(at)?;
    // Of each corner, how it is written; then every corner's step across from the one before
    // it, and then every corner's step up.
    let mut written = Vec::new();
    while written.len() <= *last.last()? {
        let how = *FONT.get(at)?;
        let again = if how & 8 != 0 { usize::from(*FONT.get(at + 1)?) } else { 0 };
        at += if how & 8 != 0 { 2 } else { 1 };
        written.extend(std::iter::repeat_n(how, again + 1));
    }
    let mut along = |short: u8, same: u8| -> Option<Vec<f64>> {
        let mut place = 0i32;
        let mut places = Vec::new();
        for how in &written {
            if how & short != 0 {
                let step = i32::from(*FONT.get(at)?);
                place += if how & same != 0 { step } else { -step };
                at += 1;
            } else if how & same == 0 {
                place += i32::from(i16::from_be_bytes(FONT.get(at..at + 2)?.try_into().ok()?));
                at += 2;
            }
            places.push(f64::from(place));
        }
        Some(places)
    };
    let (across, up) = (along(2, 16)?, along(4, 32)?);
    let corners: Vec<(f64, f64)> = across.into_iter().zip(up).collect();
    let mut first = 0;
    let ring = |last: &usize| {
        let ring = corners.get(first..=*last).map(<[_]>::to_vec);
        first = last + 1;
        ring
    };
    last.iter().map(ring).collect()
}

/// The squares a letter fills, `scale` of them to one of the font's each way: each as how far
/// across and down it is from the upper left of the letter's room, which is [`ROOM`] of the
/// font's squares wide and high. No squares for a space, and `None` for a letter the font has
/// no shape for.
pub fn squares(letter: char, scale: usize) -> Option<Vec<(usize, usize)>> {
    let outline = outline(shape(letter)?)?;
    let square = two(table(b"head")? + 18)? as f64 / (ROOM * scale) as f64;
    // A place is inside the letter if the edges that pass it on one side go round it.
    let inside = |x: f64, y: f64| {
        let edges = outline.iter().flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)));
        let passing = edges.filter(|((_, from), (_, to))| (*from <= y) != (*to <= y));
        let round: i32 = passing
            .filter(|((x1, y1), (x2, y2))| x < x1 + (y - y1) * (x2 - x1) / (y2 - y1))
            .map(|((_, from), (_, to))| if to > from { 1 } else { -1 })
            .sum();
        round != 0
    };
    let room = ROOM * scale;
    let all = (0..room).flat_map(|down| (0..room).map(move |across| (across, down)));
    // The middle of each square, in the font's measure, in which a letter's room begins at its lower left.
    let filled =
        all.filter(|(across, down)| inside((*across as f64 + 0.5) * square, ((room - down) as f64 - 0.5) * square));
    Some(filled.collect())
}
