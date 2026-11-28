//! What is drawn in squares, as the page's arcade letters are made of squares: triq's name, the
//! graph behind it, and the headings. A letter of the terminal holds two squares, one over the
//! other, so that a square is about as wide as it is high.
use super::look::{Look, mixed};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// A picture in squares: each has a colour, or has none and shows what it is drawn on.
#[derive(Debug, Clone, PartialEq)]
pub struct Squares {
    rows: Vec<Vec<Option<Color>>>,
}

impl Squares {
    pub fn new(wide: usize, high: usize) -> Self {
        Self { rows: vec![vec![None; wide]; high] }
    }

    pub fn wide(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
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

    /// The lines that show it: each letter is the half block that has its upper square's
    /// colour over its lower square's.
    pub fn lines(&self) -> Vec<Line<'static>> {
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

/// How wide and how high triq's name is, in squares.
pub const NAME: (usize, usize) = (33, 10);

/// triq's name, as on the page: four letters of the page's own font, each in its colour and
/// out of line with the one before it, with its side showing behind it and something darker
/// behind that.
pub fn name(squares: &mut Squares, look: &Look, (x, y): (usize, usize)) {
    const LETTERS: [[&str; 7]; 4] = [
        [".######", "...##..", "...##..", "...##..", "...##..", "...##..", "...##.."],
        ["######.", "##...##", "##...##", "##..###", "#####..", "##.###.", "##..###"],
        [".######", "...##..", "...##..", "...##..", "...##..", "...##..", ".######"],
        [".#####.", "##...##", "##...##", "##...##", "##.####", "##..##.", ".####.#"],
    ];
    let colours = [look.pink, look.yellow, look.cyan, look.green];
    for (at, (letter, [face, side, behind])) in LETTERS.iter().zip(colours).enumerate() {
        // Every other letter stands a square lower.
        let (x, y) = (x + at * 8, y + at % 2);
        for (shift, colour) in [(2, behind), (1, side), (0, face)] {
            squares.shape(letter, (x + shift, y + shift), colour);
        }
    }
}

/// The graph behind the top, as the workbench draws one and as the page has it: cards, and
/// wires between them in the colours of the name, which climb and fall in steps. It is drawn
/// again and again across the picture, and thins out towards the name at the left, so that
/// what is written there is read without it.
pub fn graph(squares: &mut Squares, look: &Look) {
    // One of them: how wide it is; its cards, by their upper left and how wide and high they
    // are; and its wires, from square to square. The last goes on to the next one's first card.
    const WIDE: usize = 40;
    const CARDS: [(usize, usize, usize, usize); 4] = [(2, 4, 8, 4), (17, 1, 8, 4), (16, 7, 8, 4), (32, 4, 6, 4)];
    const WIRES: [((usize, usize), (usize, usize)); 5] =
        [((10, 5), (16, 2)), ((10, 6), (15, 9)), ((25, 2), (31, 5)), ((24, 9), (31, 6)), ((38, 5), (41, 5))];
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
            (1..across - 3).for_each(|column| put(from + x + column, y + 2, look.card_line));
        }
        for (((x, y), (to_x, to_y)), colour) in WIRES.into_iter().zip(wires) {
            for across in 0..=to_x - x {
                let climbed = (to_y as f64 - y as f64) * across as f64 / (to_x - x) as f64;
                put(from + x + across, (y as f64 + climbed).round() as usize, mixed(colour, look.top, look.wires));
            }
        }
    }
}
