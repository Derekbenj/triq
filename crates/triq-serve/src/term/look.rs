//! How the terminal looks: the colours of the page, dark and light, and triq's name in the
//! squares of the page's letters.
use crate::logic::family;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// The colours of the page, by what they are for there. Of each letter of the name, and of
/// each heading: its face, and the side behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub light: bool,
    pub bg: Color,
    pub top: Color,
    pub strip: Color,
    pub raised: Color,
    pub line: Color,
    pub text: Color,
    pub ink: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub stop: Color,
    pub name: Color,
    pub prompt: Color,
    pub pink: [Color; 2],
    pub yellow: [Color; 2],
    pub cyan: [Color; 2],
    pub green: [Color; 2],
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const DARK: Look = Look {
    light: false,
    bg: rgb(0x11111b),
    top: rgb(0x151424),
    strip: rgb(0x1c1a29),
    raised: rgb(0x302a42),
    line: rgb(0x353243),
    text: rgb(0xf4f1f9),
    ink: rgb(0xd6d2e3),
    dim: rgb(0xb6b1c5),
    faint: rgb(0x8f899f),
    accent: rgb(0xc7afff),
    good: rgb(0x62f08a),
    warn: rgb(0xffd23f),
    bad: rgb(0xff9dc8),
    stop: rgb(0xff5fa8),
    name: rgb(0x38d6ff),
    prompt: rgb(0xffd23f),
    pink: [rgb(0xff5fa8), rgb(0xc41f79)],
    yellow: [rgb(0xffd23f), rgb(0xf08a1c)],
    cyan: [rgb(0x38d6ff), rgb(0x168bcb)],
    green: [rgb(0x62f08a), rgb(0x1fa957)],
};

pub const LIGHT: Look = Look {
    light: true,
    bg: rgb(0xf6f5fb),
    top: rgb(0xe9e8f1),
    strip: rgb(0xdfdde9),
    raised: rgb(0xe3dff1),
    line: rgb(0xd8d4e6),
    text: rgb(0x1d1b2b),
    ink: rgb(0x34314a),
    dim: rgb(0x58536d),
    faint: rgb(0x746e89),
    accent: rgb(0x6a45c8),
    good: rgb(0x128a42),
    warn: rgb(0xc98300),
    bad: rgb(0xc2196f),
    stop: rgb(0xd6297d),
    name: rgb(0x0b7fb5),
    prompt: rgb(0xf59b14),
    pink: [rgb(0xff5fa8), rgb(0xee3f92)],
    yellow: [rgb(0xffc21f), rgb(0xf59b14)],
    cyan: [rgb(0x2cc3f7), rgb(0x18a0dd)],
    green: [rgb(0x3ad676), rgb(0x22b45c)],
};

/// Whether the terminal says its ground is light: some say what their colours are in
/// `COLORFGBG`, as `15;0`, the letters' and then the ground's. One that says nothing is dark.
pub fn system_light() -> bool {
    let ground = std::env::var("COLORFGBG").ok().and_then(|said| said.rsplit(';').next()?.parse::<u8>().ok());
    ground.is_some_and(|ground| ground == 7 || ground == 15)
}

impl Look {
    /// Letters of that colour on the page's ground.
    pub fn of(&self, colour: Color) -> Style {
        Style::new().fg(colour).bg(self.bg)
    }

    /// The colour of a program's family, as the page has it: a family the page has no colour
    /// for is given one by its name. On a light ground it is darkened, to be read there.
    pub fn family(&self, name: &str) -> Color {
        const SPARE: [u32; 5] = [0x7de3d0, 0xc7afff, 0xff9a3d, 0x38d6ff, 0xff5fa8];
        let hex = match family(name) {
            "" => 0xc7afff,
            "algorithm" => 0x38d6ff,
            "peripheral" => 0xffd23f,
            "physics" => 0x62f08a,
            "simulator" => 0xff9a3d,
            "stack" => 0xff5fa8,
            other => SPARE[other.chars().map(|letter| letter as usize).sum::<usize>() % SPARE.len()],
        };
        // Two parts of the colour to one of the letters' own.
        let darker = |part: u32, text: u8| ((part * 2 + u32::from(text)) / 3) as u8;
        match (self.light, self.text) {
            (true, Color::Rgb(r, g, b)) => {
                Color::Rgb(darker(hex >> 16 & 255, r), darker(hex >> 8 & 255, g), darker(hex & 255, b))
            }
            _ => rgb(hex),
        }
    }

    /// triq's name, as on the page: four letters of squares, each in its colour, with its side
    /// showing behind it, one square down and to the right. Three lines of half squares.
    pub fn mark(&self) -> Vec<Line<'static>> {
        const LETTERS: [[&str; 5]; 4] = [
            ["#####", "..#..", "..#..", "..#..", "..#.."],
            ["####.", "#...#", "####.", "#..#.", "#...#"],
            ["#####", "..#..", "..#..", "..#..", "#####"],
            [".###.", "#...#", "#...#", "#..#.", ".##.#"],
        ];
        let colours = [self.pink, self.yellow, self.cyan, self.green];
        let mut squares = [[None; 25]; 6];
        // The sides first, and the faces over them.
        for (shift, part) in [(1, 1), (0, 0)] {
            for (letter, rows) in LETTERS.iter().enumerate() {
                for (row, squares_of) in rows.iter().enumerate() {
                    for (column, _) in squares_of.chars().enumerate().filter(|(_, square)| *square == '#') {
                        squares[row + shift][letter * 6 + column + shift] = Some(colours[letter][part]);
                    }
                }
            }
        }
        let half = |upper: Option<Color>, lower: Option<Color>| match (upper, lower) {
            (None, None) => Span::styled(" ", Style::new().bg(self.top)),
            (Some(upper), None) => Span::styled("▀", Style::new().fg(upper).bg(self.top)),
            (None, Some(lower)) => Span::styled("▄", Style::new().fg(lower).bg(self.top)),
            (Some(upper), Some(lower)) => Span::styled("▀", Style::new().fg(upper).bg(lower)),
        };
        let line = |row: usize| {
            Line::from(
                (0..25).map(|column| half(squares[row * 2][column], squares[row * 2 + 1][column])).collect::<Vec<_>>(),
            )
        };
        (0..3).map(line).collect()
    }
}
