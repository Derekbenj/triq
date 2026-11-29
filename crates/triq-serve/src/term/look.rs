//! How the terminal looks: the colours of the page, dark and light, each by what it is for
//! there.
use crate::logic::family;
use ratatui::style::{Color, Style};

/// The colours of the page. Of each colour of the name and the headings: the face of a letter,
/// its side, and what is behind that.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub light: bool,
    /// The grounds: of the page, of its top, and of the strip of counts under that.
    pub bg: Color,
    pub top: Color,
    pub strip: Color,
    /// A card; something on a card, as a plain button is; and what is selected.
    pub surface: Color,
    pub raised: Color,
    pub lifted: Color,
    /// What is sunk in: where a program's lines and the tool's answers are.
    pub well: Color,
    pub line: Color,
    pub edge: Color,
    pub text: Color,
    pub ink: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
    pub good: Color,
    pub good_well: Color,
    pub warn: Color,
    pub bad: Color,
    pub bad_well: Color,
    pub name: Color,
    pub prompt: Color,
    pub pink: [Color; 3],
    pub yellow: [Color; 3],
    pub cyan: [Color; 3],
    pub green: [Color; 3],
    /// How much of a family's own colour its name is written in: the rest is the text's.
    pub tint: f64,
    /// The graph behind the top: its cards, the lines on them, and how much of a wire's
    /// colour shows.
    pub card: Color,
    pub card_line: Color,
    pub wires: f64,
}

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// What starts something is green and what stops something is pink, on the dark page and on
/// the light: the button's colour, and that of the word on it.
pub const GO: (Color, Color) = (rgb(0x62f08a), rgb(0x0f2417));
pub const STOP: (Color, Color) = (rgb(0xff5fa8), rgb(0x2b0c1b));
/// What dims the page behind a window in front of it, and how much of it shows.
pub const VEIL: (Color, f64) = (rgb(0x0b0a12), 0.7);

pub const DARK: Look = Look {
    light: false,
    bg: rgb(0x11111b),
    top: rgb(0x151424),
    strip: rgb(0x1c1a29),
    surface: rgb(0x1a1927),
    raised: rgb(0x211e30),
    lifted: rgb(0x302a42),
    well: rgb(0x0d0c15),
    line: rgb(0x353243),
    edge: rgb(0x575063),
    text: rgb(0xf4f1f9),
    ink: rgb(0xd6d2e3),
    dim: rgb(0xb6b1c5),
    faint: rgb(0x8f899f),
    accent: rgb(0xc7afff),
    good: rgb(0x62f08a),
    good_well: rgb(0x16261f),
    warn: rgb(0xffd23f),
    bad: rgb(0xff9dc8),
    bad_well: rgb(0x2a1723),
    name: rgb(0x38d6ff),
    prompt: rgb(0xffd23f),
    pink: [rgb(0xff5fa8), rgb(0xc41f79), rgb(0x7a1050)],
    yellow: [rgb(0xffd23f), rgb(0xf08a1c), rgb(0xb0500f)],
    cyan: [rgb(0x38d6ff), rgb(0x168bcb), rgb(0x0b5788)],
    green: [rgb(0x62f08a), rgb(0x1fa957), rgb(0x0f6c37)],
    tint: 1.0,
    card: rgb(0x24213a),
    card_line: rgb(0x2f2b47),
    wires: 0.26,
};

/// On the light page what is behind a letter's face is not nearly as dark: what reads as depth
/// against a dark page reads as dirt against a light one.
pub const LIGHT: Look = Look {
    light: true,
    bg: rgb(0xf6f5fb),
    top: rgb(0xe9e8f1),
    strip: rgb(0xdfdde9),
    surface: rgb(0xffffff),
    raised: rgb(0xefedf7),
    lifted: rgb(0xe3dff1),
    well: rgb(0xf2f1f9),
    line: rgb(0xd8d4e6),
    edge: rgb(0xb7b1cb),
    text: rgb(0x1d1b2b),
    ink: rgb(0x34314a),
    dim: rgb(0x58536d),
    faint: rgb(0x746e89),
    accent: rgb(0x6a45c8),
    good: rgb(0x128a42),
    good_well: rgb(0xe3f7ea),
    warn: rgb(0xa66c00),
    bad: rgb(0xc2196f),
    bad_well: rgb(0xfde8f1),
    name: rgb(0x0b7fb5),
    prompt: rgb(0xb0500f),
    pink: [rgb(0xff5fa8), rgb(0xee3f92), rgb(0xd6297d)],
    yellow: [rgb(0xffc21f), rgb(0xf59b14), rgb(0xe07c0a)],
    cyan: [rgb(0x2cc3f7), rgb(0x18a0dd), rgb(0x1284bd)],
    green: [rgb(0x3ad676), rgb(0x22b45c), rgb(0x1a964b)],
    tint: 0.62,
    card: rgb(0xd9d6e6),
    card_line: rgb(0xc9c5dc),
    wires: 0.42,
};

/// Whether the terminal says its ground is light: some say what their colours are in
/// `COLORFGBG`, as `15;0`, the letters' and then the ground's. One that says nothing is dark.
pub fn system_light() -> bool {
    let ground = std::env::var("COLORFGBG").ok().and_then(|said| said.rsplit(';').next()?.parse::<u8>().ok());
    ground.is_some_and(|ground| ground == 7 || ground == 15)
}

/// Whether the name and the headings are drawn of the finer squares, eight to a letter of the
/// terminal: as was chosen, `fine` or `squares`, and with nothing chosen as the terminal is
/// known to draw. The finer squares are octants, which a terminal draws itself or not at all,
/// and it cannot be asked which: one that does not shows a box in the place of each. Rex is
/// known to draw them.
pub fn fine(chosen: &str, terminal: &str) -> bool {
    match chosen.trim() {
        "fine" => true,
        "squares" => false,
        _ => terminal == "rex",
    }
}

/// So much of a colour, and for the rest what is under it: a colour that is partly seen through.
pub fn mixed(colour: Color, under: Color, part: f64) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(under_r, under_g, under_b)) = (colour, under) else { return colour };
    let mix = |over: u8, under: u8| (f64::from(over) * part + f64::from(under) * (1.0 - part)).round() as u8;
    Color::Rgb(mix(r, under_r), mix(g, under_g), mix(b, under_b))
}

impl Look {
    /// Letters of that colour, on whatever ground they are drawn on.
    pub fn of(&self, colour: Color) -> Style {
        Style::new().fg(colour)
    }

    /// The ground of what stands a little out of what it is on: a plain button, a box that is
    /// typed in, a word that is set apart.
    pub fn out_of(&self, on: Color) -> Color {
        mixed(self.text, on, 0.1)
    }

    /// The colours a heading is written in: its letters, and their sides. On the dark page the
    /// letters are the face of the colour and the sides what is behind it. On the light page
    /// that would be pale letters with heavy sides, which are not read at this size: there the
    /// letters are the darkest of the colour, towards the text's, and the sides are pale.
    pub fn heading(&self, [face, _, behind]: [Color; 3]) -> [Color; 2] {
        match self.light {
            true => [mixed(behind, self.text, 0.7), mixed(face, self.bg, 0.5)],
            false => [face, behind],
        }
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
        mixed(rgb(hex), self.text, self.tint)
    }
}
