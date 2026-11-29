//! What is drawn in squares, as the page's arcade letters are made of squares: triq's name, the
//! graph behind it, and the headings. A letter of the terminal holds two squares, one over the
//! other, so that a square is about as wide as it is high: every terminal draws those.
//!
//! A terminal that draws octants holds eight finer squares in a letter, two across and four
//! down. Of those the headings are the page's own letters, two lines high, and the name is the
//! same letters twice as large, each over the edge of the one before it as on the page: see
//! [`font`]. A letter of the terminal has two colours and no more, so where three meet in one
//! the picture gives way: see [`Squares::lines`].
use super::font;
use super::look::{Look, mixed};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// A picture in squares: each has a colour, or has none and shows what it is drawn on.
#[derive(Debug, Clone, PartialEq)]
pub struct Squares {
    rows: Vec<Vec<Option<Color>>>,
    /// How many of its squares a letter of the terminal holds, across and down.
    held: (usize, usize),
}

impl Squares {
    /// A picture in squares that every terminal draws: two to a letter, one over the other.
    pub fn new(wide: usize, high: usize) -> Self {
        Self { rows: vec![vec![None; wide]; high], held: (1, 2) }
    }

    /// A picture in the finer squares: eight to a letter, two across and four down.
    pub fn fine(wide: usize, high: usize) -> Self {
        Self { held: (2, 4), ..Self::new(wide, high) }
    }

    pub fn wide(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    /// How many letters of the terminal wide it is when it is drawn.
    pub fn letters_wide(&self) -> usize {
        self.wide().div_ceil(self.held.0)
    }

    /// The colour of a square, if it has one.
    pub fn at(&self, x: usize, y: usize) -> Option<Color> {
        *self.rows.get(y)?.get(x)?
    }

    /// Colour a square. One that is outside the picture is not drawn.
    pub fn set(&mut self, x: usize, y: usize, colour: Color) {
        if let Some(square) = self.rows.get_mut(y).and_then(|row| row.get_mut(x)) {
            *square = Some(colour);
        }
    }

    /// Draw a shape with its upper left there: its squares are where its rows have a `#`.
    fn shape(&mut self, rows: &[&str], (x, y): (usize, usize), colour: Color) {
        for (down, row) in rows.iter().enumerate() {
            for (across, _) in row.chars().enumerate().filter(|(_, square)| *square == '#') {
                self.set(x + across, y + down, colour);
            }
        }
    }

    /// Draw another picture into this one with its upper left there, each of its squares as
    /// two by two of this one's: what is drawn in the larger squares, in a picture of the finer.
    pub fn doubled(&mut self, other: &Squares, (x, y): (usize, usize)) {
        for (down, row) in other.rows.iter().enumerate() {
            for (across, colour) in row.iter().enumerate().filter_map(|(across, colour)| Some((across, (*colour)?))) {
                for (right, below) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    self.set(x + 2 * across + right, y + 2 * down + below, colour);
                }
            }
        }
    }

    /// The lines that show it. Of two squares to a letter, each letter is the half block that
    /// has its upper square's colour over its lower square's. Of eight, it is the octant that
    /// has a square wherever the letter's colour is, on the ground of the other colour; and
    /// since that is two colours, a letter's room that holds more is drawn with fewer: see
    /// [`fine`].
    pub fn lines(&self) -> Vec<Line<'static>> {
        if self.held == (2, 4) {
            let room = |rows: &[Vec<Option<Color>>], x: usize| -> [Option<Color>; 8] {
                std::array::from_fn(|at| rows.get(at / 2).and_then(|row| *row.get(x + at % 2)?))
            };
            let line = |rows: &[Vec<Option<Color>>]| {
                Line::from((0..self.wide()).step_by(2).map(|x| fine(room(rows, x))).collect::<Vec<_>>())
            };
            return self.rows.chunks(4).map(line).collect();
        }
        let half = |upper: Option<Color>, lower: Option<Color>| match (upper, lower) {
            (None, None) => Span::raw(" "),
            (Some(upper), None) => Span::styled("▀", Style::new().fg(upper)),
            (None, Some(lower)) => Span::styled("▄", Style::new().fg(lower)),
            (Some(upper), Some(lower)) => Span::styled("▀", Style::new().fg(upper).bg(lower)),
        };
        let none = vec![None; self.wide()];
        let line = |pair: &[Vec<Option<Color>>]| {
            let lower = pair.get(1).unwrap_or(&none);
            Line::from(pair[0].iter().zip(lower).map(|(upper, lower)| half(*upper, *lower)).collect::<Vec<_>>())
        };
        self.rows.chunks(2).map(line).collect()
    }
}

/// The letter that shows a pattern of eight finer squares, two across and four down: bit
/// `2 * row + column` is set where there is a square. The octants are in the order of their
/// patterns, but for those that were letters before they were: none and all, the quarters and
/// what is made of quarters, and ten more.
pub fn octant(pattern: u8) -> char {
    const BEFORE: [(u8, char); 26] = [
        (0, ' '),
        (1, '\u{1CEA8}'),
        (2, '\u{1CEAB}'),
        (3, '\u{1FB82}'),
        (5, '▘'),
        (10, '▝'),
        (15, '▀'),
        (20, '\u{1FBE6}'),
        (40, '\u{1FBE7}'),
        (63, '\u{1FB85}'),
        (64, '\u{1CEA3}'),
        (80, '▖'),
        (85, '▌'),
        (90, '▞'),
        (95, '▛'),
        (128, '\u{1CEA0}'),
        (160, '▗'),
        (165, '▚'),
        (170, '▐'),
        (175, '▜'),
        (192, '▂'),
        (240, '▄'),
        (245, '▙'),
        (250, '▟'),
        (252, '▆'),
        (255, '█'),
    ];
    match BEFORE.iter().find(|(known, _)| *known == pattern) {
        Some((_, letter)) => *letter,
        None => {
            let before = BEFORE.iter().filter(|(known, _)| *known < pattern).count() as u32;
            char::from_u32(0x1CD00 + u32::from(pattern) - before).unwrap_or(' ')
        }
    }
}

/// How far apart two colours are.
fn apart(one: Color, other: Color) -> u32 {
    match (one, other) {
        (Color::Rgb(r, g, b), Color::Rgb(red, green, blue)) => {
            [(r, red), (g, green), (b, blue)].iter().map(|(one, other)| u32::from(one.abs_diff(*other)).pow(2)).sum()
        }
        _ => u32::from(one != other),
    }
}

/// The letter of the terminal that shows eight finer squares. A letter has a colour and a
/// ground, so a room that holds more than two is drawn with fewer:
///
/// - With the ground among them, the outline is kept before the shading: every square that
///   has a colour is drawn, in the colour that has the most of them.
/// - With no ground, the two colours with the most squares stay, and a third is drawn as the
///   one of them it is nearer to.
fn fine(room: [Option<Color>; 8]) -> Span<'static> {
    // The colours there are, the one with the most squares first: of two with as many, the
    // one that comes first.
    let mut colours: Vec<(Color, usize)> = Vec::new();
    for colour in room.iter().flatten() {
        match colours.iter_mut().find(|(known, _)| known == colour) {
            Some((_, squares)) => *squares += 1,
            None => colours.push((*colour, 1)),
        }
    }
    colours.sort_by_key(|(_, squares)| std::cmp::Reverse(*squares));
    let Some(&(most, _)) = colours.first() else { return Span::raw(" ") };
    let pattern = |drawn: &dyn Fn(Color) -> bool| -> u8 {
        room.iter().enumerate().filter(|(_, colour)| colour.is_some_and(drawn)).map(|(at, _)| 1 << at).sum()
    };
    match colours.get(1) {
        _ if room.contains(&None) => Span::styled(octant(pattern(&|_| true)).to_string(), Style::new().fg(most)),
        None => Span::styled("█", Style::new().fg(most)),
        Some(&(next, _)) => {
            let as_most = |colour: Color| colour != next && apart(colour, most) <= apart(colour, next);
            Span::styled(octant(pattern(&as_most)).to_string(), Style::new().fg(most).bg(next))
        }
    }
}

/// The shape of a letter of a heading, five squares high: the alphabet, the hyphen, and the
/// room between words.
fn shape(letter: char) -> Option<[&'static str; 5]> {
    Some(match letter.to_ascii_uppercase() {
        'A' => [".##.", "#..#", "####", "#..#", "#..#"],
        'B' => ["###.", "#..#", "###.", "#..#", "###."],
        'C' => [".###", "#...", "#...", "#...", ".###"],
        'D' => ["###.", "#..#", "#..#", "#..#", "###."],
        'E' => ["####", "#...", "###.", "#...", "####"],
        'F' => ["####", "#...", "###.", "#...", "#..."],
        'G' => [".###", "#...", "#.##", "#..#", ".###"],
        'H' => ["#..#", "#..#", "####", "#..#", "#..#"],
        'I' => ["###", ".#.", ".#.", ".#.", "###"],
        'J' => ["..##", "...#", "...#", "#..#", ".##."],
        'K' => ["#..#", "#.#.", "##..", "#.#.", "#..#"],
        'L' => ["#...", "#...", "#...", "#...", "####"],
        'M' => ["#...#", "##.##", "#.#.#", "#...#", "#...#"],
        'N' => ["#..#", "##.#", "#.##", "#..#", "#..#"],
        'O' => [".##.", "#..#", "#..#", "#..#", ".##."],
        'P' => ["###.", "#..#", "###.", "#...", "#..."],
        'Q' => [".##.", "#..#", "#..#", "#.#.", ".#.#"],
        'R' => ["###.", "#..#", "###.", "#.#.", "#..#"],
        'S' => [".###", "#...", ".##.", "...#", "###."],
        'T' => ["###", ".#.", ".#.", ".#.", ".#."],
        'U' => ["#..#", "#..#", "#..#", "#..#", ".##."],
        'V' => ["#...#", "#...#", ".#.#.", ".#.#.", "..#.."],
        'W' => ["#...#", "#...#", "#.#.#", "##.##", "#...#"],
        'X' => ["#..#", "#..#", ".##.", "#..#", "#..#"],
        'Y' => ["#.#", "#.#", ".#.", ".#.", ".#."],
        'Z' => ["####", "...#", ".##.", "#...", "####"],
        '-' => ["...", "...", "###", "...", "..."],
        ' ' => ["..", "..", "..", "..", ".."],
        _ => return None,
    })
}

/// Words in the letters of a heading: each letter's face, and behind it its side, a square
/// down and to the right. None, if one of the letters has no shape here.
pub fn letters(words: &str, [face, side]: [Color; 2]) -> Option<Squares> {
    let shapes: Vec<[&str; 5]> = words.chars().map(shape).collect::<Option<_>>()?;
    // After each letter a square of room, in which its side is.
    let wide = shapes.iter().map(|shape| shape[0].len() + 1).sum();
    let mut squares = Squares::new(wide, 6);
    // The sides first, and the faces over them.
    for (shift, colour) in [(1, side), (0, face)] {
        let mut x = shift;
        for shape in &shapes {
            squares.shape(shape, (x, shift), colour);
            x += shape[0].len() + 1;
        }
    }
    Some(squares)
}

/// Words in the page's own letters, of the finer squares: each letter in a room of eight by
/// eight, which is two lines high. They are in one colour. A side behind them, as the larger
/// squares have it, would be a third colour in most of the rooms it fell in. None, if the
/// font has no shape for one of the letters.
pub fn fine_letters(words: &str, colour: Color) -> Option<Squares> {
    let words = words.to_uppercase();
    let mut squares = Squares::fine(words.chars().count() * font::ROOM, font::ROOM);
    for (at, letter) in words.chars().enumerate() {
        for (across, down) in font::squares(letter, 1)? {
            squares.set(at * font::ROOM + across, down, colour);
        }
    }
    Some(squares)
}

/// How wide and how high triq's name is in the finer squares.
pub const FINE_NAME: (usize, usize) = (54, 20);

/// triq's name of the finer squares: the page's own letters, twice as large as a heading's,
/// each in its colour. As on the page, each stands over the edge of the one before it, and
/// every other one lower; behind each is its side, down and to the right, and behind that the
/// deep of its colour. They stand upright: turned a little, as the page has them, letters
/// this small come out ragged.
pub fn fine_name(squares: &mut Squares, look: &Look, (x, y): (usize, usize)) {
    let colours = [look.pink, look.yellow, look.cyan, look.green];
    for (at, (letter, [face, side, deep])) in "TRIQ".chars().zip(colours).enumerate() {
        let filled = font::squares(letter, 2).unwrap_or_default();
        let (x, y) = (x + at * 12, y + at % 2 * 2);
        // From what is furthest behind to the face.
        for (behind, colour) in [(4, deep), (3, deep), (2, side), (1, side), (0, face)] {
            filled.iter().for_each(|(across, down)| squares.set(x + across + behind, y + down + behind, colour));
        }
    }
}

/// How wide and how high triq's name is, in squares.
pub const NAME: (usize, usize) = (25, 7);

/// triq's name: four letters of squares, each in its colour and out of line with the one
/// before it, with its side showing behind it, a square down and to the right.
pub fn name(squares: &mut Squares, look: &Look, (x, y): (usize, usize)) {
    const LETTERS: [[&str; 5]; 4] = [
        ["#####", "..#..", "..#..", "..#..", "..#.."],
        ["####.", "#...#", "####.", "#..#.", "#...#"],
        ["#####", "..#..", "..#..", "..#..", "#####"],
        [".###.", "#...#", "#...#", "#..#.", ".##.#"],
    ];
    let colours = [look.pink, look.yellow, look.cyan, look.green];
    for (at, (letter, [face, side, _])) in LETTERS.iter().zip(colours).enumerate() {
        // Every other letter stands a square lower.
        let (x, y) = (x + at * 6, y + at % 2);
        squares.shape(letter, (x + 1, y + 1), side);
        squares.shape(letter, (x, y), face);
    }
}

/// The graph behind the top, as the workbench draws one and as the page has it: cards, and
/// wires between them in the colours of the name, which climb and fall in steps. It is drawn
/// again and again across the picture, and thins out towards the name at the left, so that
/// what is written there is read without it.
pub fn graph(squares: &mut Squares, look: &Look) {
    // One of them: how wide it is; its cards, by their upper left and how wide and high they
    // are; and its wires, from square to square. The last goes on to the next one's first card.
    const WIDE: usize = 36;
    const CARDS: [(usize, usize, usize, usize); 4] = [(2, 3, 7, 3), (14, 0, 7, 3), (13, 5, 7, 3), (27, 3, 6, 3)];
    const WIRES: [((usize, usize), (usize, usize)); 5] =
        [((9, 4), (13, 1)), ((9, 5), (12, 6)), ((21, 1), (26, 4)), ((20, 6), (26, 5)), ((33, 4), (37, 4))];
    let wide = squares.wide();
    let wires = [look.pink[0], look.cyan[0], look.yellow[0], look.green[0], look.accent];
    // How much of it shows so far across: nothing at the left, and all of it from near the middle.
    let mut put = |x: usize, y: usize, colour: Color| {
        let shows = ((x as f64 / wide as f64 - 0.04) / 0.42).clamp(0.0, 1.0);
        if shows > 0.0 {
            squares.set(x, y, mixed(colour, look.top, shows));
        }
    };
    for from in (0..wide).step_by(WIDE) {
        for (x, y, across, down) in CARDS {
            for (row, column) in (0..down).flat_map(|row| (0..across).map(move |column| (row, column))) {
                // Its top is a bar; under that it is seen through, with a line on it.
                let colour = if row == 0 { look.card } else { mixed(look.card, look.top, 0.45) };
                put(from + x + column, y + row, colour);
            }
            (1..across - 3).for_each(|column| put(from + x + column, y + 1, look.card_line));
        }
        for (((x, y), (to_x, to_y)), colour) in WIRES.into_iter().zip(wires) {
            for across in 0..=to_x - x {
                let climbed = (to_y as f64 - y as f64) * across as f64 / (to_x - x) as f64;
                put(from + x + across, (y as f64 + climbed).round() as usize, mixed(colour, look.top, look.wires));
            }
        }
    }
}
